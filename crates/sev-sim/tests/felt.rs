//! Bodies that can be felt: a crowd is something to push through, neither air nor a wall. Marks 17, 18, 19 and 21.

mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::bot::Bot;
use sev_sim::geom::{self, dir, yaw_of};
use sev_sim::rng::Rng;
use sev_sim::tune::*;
use sev_sim::*;
use std::f32::consts::{PI, TAU};

const KINDS: [ZombieKind; 8] = [
    ZombieKind::Shuffler,
    ZombieKind::Sprinter,
    ZombieKind::Boxer,
    ZombieKind::Hugger,
    ZombieKind::Drummer,
    ZombieKind::Rammer,
    ZombieKind::Stitcher,
    ZombieKind::Lobber,
];
const STILL: Mind = Mind::Recover { t: 0.0, total: 1e9 };
const TOUCH: f32 = RADIUS_BODY + SAMURAI_RADIUS;

/// What a scene with nobody in it but these does, kept from having others in it.
fn only(place: Place, players: u8, seed: u64, whom: &[(ZombieKind, Vec2, Mind)]) -> Sim {
    let mut s = Sim::new(RunConfig { place, players, seed, scenario: Scenario::Quiet, passages: false, ..RunConfig::default() });
    let first = s.world().pieces[0].id;
    // The one that comes with the scene stands far off.
    let away = far_off(place, whom.first().map_or(Vec2::ZERO, |w| w.1));
    for &(kind, at, mind) in whom {
        s.spawn_zombie(kind, at, 0.0);
        let p = s.world_mut().pieces.last_mut().unwrap();
        (p.mind, p.vel, p.y, p.vy) = (mind, Vec2::ZERO, 0.0, 0.0);
        (p.timer, p.timer2) = (at.x, at.y);
    }
    let p = s.world_mut().pieces.iter_mut().find(|p| p.id == first).unwrap();
    (p.pos, p.mind) = (away, STILL);
    s
}

/// The gate that is furthest from here, a step inside.
fn far_off(place: Place, from: Vec2) -> Vec2 {
    let gates = Arena::of(place).spawns.iter().map(|g| g.pos + g.facing * 1.5);
    gates.max_by(|a, b| a.distance(from).total_cmp(&b.distance(from))).unwrap()
}

fn deepest(s: &Sim) -> f32 {
    overlaps(s.world()).iter().map(|o| o.2).fold(0.0, f32::max)
}

/// Runs north from two metres before somebody who stands at the origin of an open place, `off` metres beside their middle. Gives the deepest overlap, the
/// speed over the first 0.15 s of touching, how far they got in a second from the first touch, and how far the other one was moved.
fn run_at(kind: ZombieKind, mind: Mind, off: f32) -> (f32, f32, f32, f32) {
    let at = vec2(0.0, 3.0);
    let mut s = only(Place::Fair, 1, 3, &[(kind, at, mind)]);
    s.world_mut().players[0].pos = at + vec2(off, 2.0);
    let input = PlayerInput { mv: vec2(0.0, -1.0), action: None, action_num: 0 };
    let (mut deep, mut met): (f32, Option<(u32, Vec2)>) = (0.0, None);
    let (mut speed, mut far) = (f32::NAN, 0.0);
    for _ in 0..3 * TICK_HZ {
        let was = s.world().players[0].pos;
        s.world_mut().players[0].shield = 1.0;
        s.step(&[input]);
        let me = s.world().players[0].pos;
        deep = deep.max(deepest(&s));
        let other =
            s.world().pieces.iter().find(|p| p.kind == kind && p.pos.distance(at) < 6.0 && p.mind != STILL || p.pos.distance(at) < 3.0);
        if met.is_none() && other.is_some_and(|p| p.pos.distance(me) < TOUCH + 0.01) {
            met = Some((s.world().tick, was));
        }
        if let Some((since, from)) = met {
            let ticks = s.world().tick - since + 1;
            if ticks == 9 {
                speed = from.distance(me) / (9.0 * DT);
            }
            if ticks == TICK_HZ {
                far = from.distance(me);
                break;
            }
        }
    }
    let moved = s.world().pieces.iter().filter(|p| p.pos.distance(at) < 6.0).map(|p| p.pos.distance(at)).fold(0.0, f32::max);
    (deep, speed, far, moved)
}

/// Marks 17 and point 2: running at somebody.
#[test]
fn running_at_somebody_who_stands_pushes_them() {
    let firm = Mind::WindUp { attack: AttackKind::Swat, t: 0.0, total: 1e9 };
    let mut faults = Vec::new();
    for kind in KINDS {
        for (name, mind) in [("stands", STILL), ("winds up", firm)] {
            for off in [0.0, 0.2, 0.4, 0.6] {
                let (deep, speed, far, moved) = run_at(kind, mind, off);
                println!(
                    "{kind:?} {name}, {off} m beside: {deep:.3} m deep, {:.0} % of the speed, {far:.2} m in a second, moved {moved:.2} m",
                    speed / RUN_SPEED * 100.0
                );
                if deep > 0.05 {
                    faults.push(format!("{kind:?} {name} {off}: {deep:.3} m deep"));
                }
                let stands = mind == firm || kind == ZombieKind::Rammer;
                if stands != (moved < 0.01) {
                    faults.push(format!("{kind:?} {name} {off}: moved {moved:.2} m"));
                }
                if off == 0.0 && !stands && kind != ZombieKind::Sprinter && !(0.40..0.56).contains(&(speed / RUN_SPEED)) {
                    faults.push(format!("{kind:?} {name}: {:.0} % of the speed", speed / RUN_SPEED * 100.0));
                }
                if off == 0.6 && speed / RUN_SPEED < 0.80 {
                    faults.push(format!("{kind:?} {name} at its side: {:.0} % of the speed", speed / RUN_SPEED * 100.0));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// Places for a ring: in the open, or a samurai in a corner with the way into it.
fn places(place: Place) -> (Vec<Vec2>, Vec<(Vec2, Vec2)>) {
    let arena = Arena::of(place);
    let (mut open, mut corners) = (Vec::new(), Vec::new());
    let (lo, hi) = (arena.bounds.min, arena.bounds.max);
    for (x, y) in (0..400).flat_map(|x| (0..300).map(move |y| (x, y))) {
        let at = lo + (hi - lo) * vec2(x as f32 / 400.0, y as f32 / 300.0);
        let near = |far: f32| arena.barriers.iter().any(|b| at.distance(at.clamp(b.min, b.max)) < far);
        if geom::is_free(arena, at, 3.0) && !near(3.0) {
            open.push(at);
        }
        if !geom::is_free(arena, at, SAMURAI_RADIUS) || near(2.5) {
            continue;
        }
        for into in [vec2(1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, -1.0)] {
            let shut = |d: Vec2| {
                (0..4).all(|k| !geom::is_free(arena, at + d * 0.25 - (Vec2::ONE - d.abs()) * into * 0.2 * k as f32, SAMURAI_RADIUS))
            };
            let free = (0..5).all(|k| {
                let d = geom::dir(yaw_of(-into) + (k as f32 - 2.0) * TAU / 30.0);
                (4..=9).all(|m| geom::is_free(arena, at + d * 0.25 * m as f32, RADIUS_BODY))
            });
            if shut(vec2(into.x, 0.0)) && shut(vec2(0.0, into.y)) && free {
                corners.push((at, into.normalize()));
            }
        }
    }
    // The outer ones are round.
    let round = arena.bounds.corner_radius;
    for k in 0..4 * 13 {
        let far = vec2([1.0, 1.0, -1.0, -1.0][k / 13], [1.0, -1.0, 1.0, -1.0][k / 13]);
        let middle = far * ((hi - lo) * 0.5 - round) + (hi + lo) * 0.5;
        let into = dir(yaw_of(far) + (k % 13) as f32 * 0.05 - 0.3);
        corners.push((middle + into * (round - SAMURAI_RADIUS - 0.001), into));
    }
    (open, corners)
}

struct Ring {
    s: Sim,
    /// Beyond it there is nobody: the corner itself.
    corner: Option<Vec2>,
    /// How many of them wound up as it began.
    firm: usize,
}

/// Eight whole ones round a samurai, shoulder to shoulder, up to four of them winding up or striking. In a corner, where that many do not get to them at once, in rows.
fn ring(place: Place, kind: ZombieKind, open: Option<Vec2>, corner: Option<(Vec2, Vec2)>, rng: &mut Rng, seed: u64) -> Option<Ring> {
    let arena = Arena::of(place);
    let me = open.or(corner.map(|c| c.0))?;
    let mut spots: Vec<Vec2> = Vec::new();
    if open.is_some() {
        let (turn, far) = (rng.range(0.0, TAU), rng.range(1.05, 1.3));
        spots.extend((0..8).map(|k| me + dir(turn + k as f32 * TAU / 8.0) * far));
    } else {
        let turn = rng.range(0.0, 0.3);
        for row in 0..12 {
            for k in 0..24 {
                let at = me + dir(turn + k as f32 * TAU / 24.0) * (0.8 + 0.2 * row as f32);
                if spots.len() < 8 && geom::is_free(arena, at, RADIUS_BODY) && spots.iter().all(|s| s.distance(at) > 0.76) {
                    spots.push(at);
                }
            }
        }
    }
    if spots.len() < 8 {
        return None;
    }
    let firm = rng.below(5);
    let whom: Vec<(ZombieKind, Vec2, Mind)> = (0..8)
        .map(|k| {
            // No more Rammers are ever on their feet than two.
            let kind = if kind == ZombieKind::Rammer && k * 3 % 8 >= 2 { ZombieKind::Shuffler } else { kind };
            let attack = match kind {
                ZombieKind::Boxer => AttackKind::Jab,
                ZombieKind::Hugger => AttackKind::Hug,
                _ => AttackKind::Swat,
            };
            let mind = if k * 5 % 8 < firm { Mind::WindUp { attack, t: rng.range(0.0, 0.6), total: 0.7 } } else { Mind::Roam };
            (kind, spots[k], mind)
        })
        .collect();
    let mut s = only(place, 1, seed, &whom);
    for p in s.world_mut().pieces.iter_mut() {
        p.aim = yaw_of(me - p.pos);
        p.yaw = p.aim;
    }
    s.world_mut().players[0].pos = me;
    Some(Ring { s, corner: corner.map(|c| c.0 + c.1 * 0.5), firm })
}

impl Ring {
    /// Those who are whole or torsos and near.
    fn bodies(&self) -> impl Iterator<Item = &Piece> {
        let me = self.s.world().players[0].pos;
        self.s.world().pieces.iter().filter(move |p| matches!(p.shape, Shape::Whole | Shape::Upper) && p.pos.distance(me) < 6.0)
    }
    /// Out: nobody touches them any more, and all who are still whole, if any are, with the corner, are on one side.
    fn is_out(&self) -> bool {
        let me = self.s.world().players[0].pos;
        if self.bodies().any(|p| p.pos.distance(me) < TOUCH) {
            return false;
        }
        let mut round: Vec<f32> =
            self.bodies().filter(|p| p.shape == Shape::Whole).map(|p| p.pos).chain(self.corner).map(|p| yaw_of(p - me)).collect();
        round.sort_by(f32::total_cmp);
        let last = round.last().map_or(0.0, |l| l - TAU);
        round.iter().scan(last, |then, a| Some(a - std::mem::replace(then, *a))).fold(0.0, f32::max) > TAU / 2.0 || round.is_empty()
    }
    /// Where somebody would go who sees who stands firm and where the walls are, and who does not turn round on their way for little.
    fn way_out(&self, was: Vec2) -> Vec2 {
        let (me, w) = (self.s.world().players[0].pos, self.s.world());
        let bad = |d: Vec2| {
            let wall = (1..=6).filter(|k| !geom::is_free(w.ground().arena, me + d * 0.4 * *k as f32, SAMURAI_RADIUS)).count() as f32;
            let people = self.bodies().map(|p| {
                let to = p.pos - me;
                let across = (to - d * to.dot(d)).length();
                let firm = p.kind == ZombieKind::Rammer || matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. });
                if to.dot(d) <= 0.0 || across > TOUCH {
                    0.0
                } else if firm {
                    4.0 * (1.0 - across / TOUCH) + 1.0
                } else {
                    0.7
                }
            });
            wall * 2.0 + people.sum::<f32>() - 1.5 * d.dot(was)
        };
        (0..24).map(|k| dir(k as f32 * TAU / 24.0)).min_by(|a, b| bad(*a).total_cmp(&bad(*b))).unwrap()
    }
}

impl Ring {
    /// The way out for somebody with a blade: at those first who are about to strike, else where they would go anyhow.
    fn where_to_cut(&self, was: Vec2) -> Vec2 {
        let me = self.s.world().players[0].pos;
        let out = self.way_out(was);
        let good = |d: Vec2| {
            let met = self.bodies().map(|p| {
                let to = p.pos - me;
                let inside = to.length() < SLASH_REACH && to.dot(d) > to.length() * (SLASH_ARC * 0.5 - 0.1).cos();
                match p.mind {
                    Mind::WindUp { t, total, .. } if inside => 3.0 + t / total,
                    _ => 0.0,
                }
            });
            met.sum::<f32>() + out.dot(d)
        };
        (0..24).map(|k| dir(k as f32 * TAU / 24.0)).max_by(|a, b| good(*a).total_cmp(&good(*b))).unwrap()
    }
}

/// Mark 18: out of a ring of eight, by rolling or by cutting, in 1.5 s, in every one of a thousand places for each kind.
fn ways_out(how: &str) {
    let mut faults = Vec::new();
    let all: Vec<_> = [Place::Fair, Place::Bath].map(|p| (p, places(p))).into();
    for (place, (open, corners)) in &all {
        println!("{place:?}: {} open places, {} in corners", open.len(), corners.len());
        assert!(open.len() > 50 && corners.len() > 5);
    }
    for (n, kind) in KINDS.into_iter().enumerate() {
        let mut rng = Rng::new(100 + n as u64);
        let (mut tried, mut out, mut slowest, mut deep, mut hurt) = ([0; 2], [0; 2], 0, 0.0f32, 0);
        let mut skipped = 0;
        // By how many wind up: tried, out, and of those who are not, hurt on the way.
        let mut by_firm = [[0; 3]; 5];
        while tried[0] + tried[1] < 1000 {
            let k = tried[0] + tried[1];
            let (place, (open, corners)) = &all[k / 2 % 2];
            let in_corner = k % 2 == 1;
            let spot = (!in_corner).then(|| open[rng.below(open.len())]);
            let corner = in_corner.then(|| corners[rng.below(corners.len())]);
            let Some(mut r) = ring(*place, kind, spot, corner, &mut rng, k as u64 + skipped) else {
                skipped += 1;
                assert!(skipped < 20_000, "no room for eight");
                continue;
            };
            tried[in_corner as usize] += 1;
            let (mut num, mut way) = (0, Vec2::ZERO);
            let start = r.s.world().players[0].pos;
            let (mut done, was_hurt) = (None, hurt);
            for t in 1..=90 {
                let free = r.s.world().players[0].stance == Stance::Free;
                let mut input = PlayerInput { mv: way, action: None, action_num: num };
                if free {
                    way = if how == "rolling" { r.way_out(way) } else { r.where_to_cut(way) };
                    num += 1;
                    let action = match how {
                        "rolling" => Action::Roll,
                        _ => Action::Slash(if num % 2 == 0 { Swing::Left } else { Swing::Right }),
                    };
                    input = PlayerInput { mv: way, action: Some(action), action_num: num };
                }
                r.s.step(&[input]);
                deep = deep.max(deepest(&r.s));
                hurt += r.s.events().iter().filter(|e| matches!(e, Event::Hurt { .. })).count();
                if r.is_out() {
                    done = Some(t);
                    break;
                }
            }
            let row = &mut by_firm[r.firm];
            row[0] += 1;
            row[1] += done.is_some() as usize;
            row[2] += (done.is_none() && hurt > was_hurt) as usize;
            match done {
                Some(t) => {
                    out[in_corner as usize] += 1;
                    slowest = slowest.max(t);
                }
                None => {
                    let me = &r.s.world().players[0];
                    if faults.len() < 12 {
                        faults.push(format!(
                            "{kind:?} {place:?} from {start} corner {in_corner}, seed {}: at {} {:?}",
                            k as u64 + skipped,
                            me.pos,
                            me.stance
                        ));
                    }
                }
            }
        }
        println!(
            "{how}, {kind:?}: open {} of {}, corner {} of {}, slowest {:.2} s, deepest {deep:.3} m, hurt {hurt}, by how many wind up {by_firm:?}",
            out[0],
            tried[0],
            out[1],
            tried[1],
            slowest as f32 * DT
        );
        if out[0] + out[1] < 1000 {
            faults.push(format!("{kind:?}: {} of 1000 out by {how}", out[0] + out[1]));
        }
        if deep > 0.10 {
            faults.push(format!("{kind:?}: {deep:.3} m deep"));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn out_of_a_ring_of_eight_by_rolling() {
    ways_out("rolling");
}

#[test]
fn out_of_a_ring_of_eight_by_cutting() {
    ways_out("cutting");
}

/// What becomes of the samurai whom the making of room moves in a tick.
#[derive(Default, Debug)]
struct Room {
    /// Further than 0.4 m, than 1 m, and than the 1.3 m that are the most; and the furthest.
    over: [u32; 3],
    most: f32,
    /// Hurt in the same tick.
    hurt: u32,
    /// Moved over 0.4 m, not hurt, and nothing that keeps the next blow off them.
    bare: u32,
    /// Hurt in the 0.2 s after.
    soon: u32,
    last: [Option<(u64, u32)>; MAX_PLAYERS],
}

impl Room {
    fn see(&mut self, s: &Sim) {
        let (w, seed) = (s.world(), s.config().seed);
        for (k, (me, moved)) in w.players.iter().zip(*s.made_room()).enumerate() {
            let hit = |e: &Event| matches!(*e, Event::Hurt { player, .. } | Event::Tripped { player, .. } if player as usize == k);
            let hurt = s.events().iter().any(hit);
            let since = self.last[k].filter(|(run, tick)| *run == seed && (*tick + 1..=*tick + 12).contains(&w.tick));
            self.soon += (hurt && since.is_some()) as u32;
            self.most = self.most.max(moved);
            for (over, far) in self.over.iter_mut().zip([FAR_ENOUGH, 1.0, 1.3 + 1e-3]) {
                *over += (moved > far) as u32;
            }
            if moved > FAR_ENOUGH && !matches!(me.stance, Stance::Down { .. } | Stance::Away { .. }) {
                self.hurt += hurt as u32;
                self.bare += (!hurt && me.shield < 0.2 - 1e-4) as u32;
                self.last[k] = Some((seed, w.tick));
            }
        }
    }

    fn faults(&self) -> Vec<String> {
        let all =
            [(self.over[2], "moved more than 1.3 m in a tick"), (self.bare, "moved far without a shield"), (self.soon, "hurt right after")];
        all.iter().filter(|f| f.0 > 0).map(|f| format!("{} {}, the furthest {:.2} m", f.0, f.1, self.most)).collect()
    }
}

/// Marks 17 and 19 in whole runs: scripted players of every number, and restless ones who press anything, in every place.
#[test]
fn nobody_is_in_anybody_or_in_a_wall_in_whole_runs() {
    let mut faults = Vec::new();
    for restless in [false, true] {
        let (mut touching, mut over, mut deep, mut stride) = (0u32, [0u32; 2], 0.0f32, 0.0f32);
        let mut room = Room::default();
        for (n, place) in Place::ALL.into_iter().enumerate() {
            for players in 1..=4u8 {
                for scenario in [Scenario::Run, Scenario::Night] {
                    let seed = (n * 10 + players as usize) as u64;
                    let mut s = sim_in(place, players, scenario, seed);
                    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
                    let mut hands = vec![(Rng::new(seed), PlayerInput::default()); players as usize];
                    // The last bump into somebody, and the last kick of something small.
                    let mut told = [[None::<u32>; 2]; MAX_PLAYERS];
                    for _ in 0..150 * TICK_HZ {
                        if s.world().over.is_some() {
                            break;
                        }
                        // Nobody falls for good, so that there is a crowd.
                        s.world_mut().players.iter_mut().for_each(|p| p.balance = 3);
                        let inputs: Vec<PlayerInput> = if restless {
                            hands.iter_mut().map(|(rng, was)| random_input(rng, was)).collect()
                        } else {
                            bots.iter_mut().map(|b| b.input(s.world())).collect()
                        };
                        let then: Vec<Vec2> = s.world().players.iter().map(|p| p.pos).collect();
                        s.step(&inputs);
                        check_world(&s);
                        room.see(&s);
                        for e in s.events() {
                            if let Event::Bumped { player, piece, .. } = *e {
                                let there = s.world().pieces.iter().find(|p| p.id == piece);
                                let small = there.is_some_and(|p| !matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs));
                                let (told, now) = (&mut told[player as usize], s.world().tick);
                                // Only a bump right after a kick is told all the same.
                                let near = told[..=small as usize].iter().flatten().any(|t| now - t < 24);
                                assert!(!near, "two bumps within 0.4 s");
                                told[small as usize] = Some(now);
                            }
                        }
                        for (k, id, d) in overlaps(s.world()) {
                            touching += 1;
                            over[0] += (d > 0.05) as u32;
                            over[1] += (d > 0.10) as u32;
                            deep = deep.max(d);
                            if d > 0.10 && faults.len() < 10 {
                                let p = s.world().pieces.iter().find(|p| p.id == id).unwrap();
                                faults.push(format!(
                                    "{place:?} {players} {scenario:?} tick {}: {d:.2} m, {:?} {:?} {:?}, {:?}",
                                    s.world().tick,
                                    p.kind,
                                    p.shape,
                                    p.mind,
                                    s.world().players[k].stance
                                ));
                            }
                        }
                        for (me, was) in s.world().players.iter().zip(&then) {
                            stride = stride.max(me.pos.distance(*was));
                        }
                    }
                }
            }
        }
        println!("restless {restless}: {touching} ticks of touching, over 5 cm {}, over 10 cm {}, deepest {deep:.3} m, longest stride {stride:.3} m", over[0], over[1]);
        println!("  {room:?}");
        if over[1] > 0 || over[0] * 100 > touching || touching < 1000 {
            faults.push(format!("restless {restless}: {touching}, {over:?}, {deep:.3}"));
        }
        faults.extend(room.faults());
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// Somebody who only presses these.
fn press(mv: Vec2, action: Option<Action>) -> PlayerInput {
    PlayerInput { mv, action, action_num: 1 }
}

/// Point 3: a roll shoulders aside who is in its way, by 0.8 m, and gets three quarters as far past one, half as far past two and more. Not past a Rammer.
#[test]
fn a_roll_shoulders_aside_and_loses_a_quarter_for_each() {
    let from = vec2(-4.0, 4.5);
    let roll = |whom: &[(ZombieKind, Vec2, Mind)]| {
        let mut s = only(Place::Fair, 1, 5, whom);
        s.world_mut().players[0].pos = from;
        let mut deep = 0.0f32;
        while matches!(s.world().players[0].stance, Stance::Roll { .. }) || s.world().tick == 0 {
            // Of the way itself, without the step after it.
            let mv = if s.world().tick == 0 { Vec2::X } else { Vec2::ZERO };
            if matches!(s.world().players[0].stance, Stance::Roll { t, .. } if t > ROLL_TIME - 1.5 * DT) {
                break;
            }
            s.step(&[press(mv, Some(Action::Roll))]);
            deep = deep.max(deepest(&s));
        }
        assert!(deep < 0.05, "{deep}");
        let side = whom.iter().map(|w| s.world().pieces.iter().map(|p| p.pos.distance(w.1)).fold(f32::MAX, f32::min)).collect::<Vec<_>>();
        (s.world().players[0].pos.x - from.x, side)
    };
    let at = |x: f32, y: f32| from + vec2(x, y);
    let long = roll(&[]).0;
    let past = |n: usize| {
        let row = [at(0.8, 0.1), at(1.7, -0.1), at(2.6, 0.1)];
        let whom: Vec<_> = row[..n].iter().map(|&p| (ZombieKind::Shuffler, p, STILL)).collect();
        roll(&whom)
    };
    let (one, two, three) = (past(1), past(2), past(3));
    println!(
        "a roll of {long:.2} m: past one {:.2} {:.2?}, past two {:.2} {:.2?}, past three {:.2} {:.2?}",
        one.0, one.1, two.0, two.1, three.0, three.1
    );
    assert!((one.0 / long - 0.75).abs() < 0.04 && (0.7..1.3).contains(&one.1[0]), "{one:?}");
    assert!((0.5..0.66).contains(&(two.0 / long)) && (0.48..0.62).contains(&(three.0 / long)), "{two:?} {three:?}");
    let (far, moved) = roll(&[(ZombieKind::Rammer, at(1.5, 0.0), STILL)]);
    println!("at a Rammer: {far:.2} m, moved {moved:?}");
    assert!(moved[0] < 1e-3);
    // A torso of it as well; and whoever winds up is shouldered, but not off its line.
    let winds = Mind::WindUp { attack: AttackKind::Swat, t: 0.0, total: 1e9 };
    let (far, moved) = roll(&[(ZombieKind::Shuffler, at(0.8, 0.1), winds)]);
    assert!(far > 0.7 * long && moved[0] > 0.7, "{far} {moved:?}");
}

/// Where lines and circles have been announced they stay, whoever is pushed or shouldered: and so does the way that is run.
#[test]
fn what_is_announced_stays_where_it_is() {
    let (mut dashes, mut shouldered) = (0, 0);
    let mut rng = Rng::new(4);
    for n in 0..300 {
        let at = vec2(-4.0, 4.5);
        let mut s = only(Place::Fair, 1, n, &[(ZombieKind::Sprinter, at + vec2(3.0, rng.range(-0.3, 0.3)), Mind::Roam)]);
        s.world_mut().players[0].pos = at;
        let (roll, mut line, mut place) = (rng.below(45) as u32 + 1, None, None);
        for t in 0..150 {
            s.world_mut().players[0].shield = 1.0;
            let mv = if t >= roll { Vec2::X } else { Vec2::ZERO };
            s.step(&[press(mv, (t >= roll).then_some(Action::Roll))]);
            let w = s.world();
            let p = w.pieces.iter().find(|p| p.kind == ZombieKind::Sprinter).unwrap();
            let way = w.ways.iter().find(|w| w.piece == p.id).copied();
            if let (Some(was), Some(now)) = (line, way) {
                assert_eq!(was, now, "seed {n} tick {t}");
            }
            if line.is_none() && way.is_some() {
                place = Some(p.pos);
            }
            if let (Mind::WindUp { .. }, Some(place)) = (p.mind, place) {
                shouldered += (p.pos.distance(place) > 0.5) as u32;
            }
            if let (Mind::Strike { attack: AttackKind::Dash, t, .. }, Some(way)) = (p.mind, way) {
                dashes += (t < 0.5 * DT) as u32;
                let (from, along) = (way.points[0], (way.points[1] - way.points[0]).normalize());
                let off = (p.pos - from).perp_dot(along).abs();
                assert!(off < 0.01 && from.distance(place.unwrap()) < 0.001, "seed {n} at {t}: {off} m beside its line");
            }
            line = way.or(line.filter(|_| !matches!(p.mind, Mind::Recover { .. } | Mind::Roam)));
        }
    }
    println!("{dashes} dashes, {shouldered} ticks out of their place while they wound up");
    assert!(dashes > 200 && shouldered > 100);
}

/// Whoever winds up plants their feet: up to four who run at them push them on for 0.15 s and no longer, never into anything hard, and by the time they
/// strike they are back where they announced it, but for a samurai in between or a corner that is too far round. Nobody moves a Rammer.
#[test]
fn whoever_winds_up_plants_their_feet_first() {
    let mut rng = Rng::new(77);
    let (mut faults, mut blows, mut pushed, mut most) = (Vec::new(), 0, 0, 0.0f32);
    // Struck from elsewhere: how many, how far off, and how many of them with nobody in between.
    let (mut off, mut furthest, mut alone) = (0, 0.0f32, 0);
    for n in 0..6000u64 {
        let place = Place::ALL[n as usize % 2];
        let arena = Arena::of(place);
        let fallen = if place == Place::Fair { rng.below(1 << arena.stalls.len()) as u8 } else { 0 };
        let ground = Ground { fallen, ..Ground::clear(arena) };
        let (lo, hi) = (arena.bounds.min, arena.bounds.max);
        let at = vec2(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
        let (kind, parts) = [
            (KINDS[rng.below(8)], Parts::ALL),
            (KINDS[rng.below(8)], Parts::ALL.without(Parts::LEGS)),
            (ZombieKind::Sprinter, Parts::LEGS),
        ][rng.below(8).saturating_sub(5)];
        let r = sev_sim::cut::radius_of(sev_sim::cut::shape_of(parts));
        // Every other one beside something hard.
        if !free(ground, at, r) || n % 4 < 2 && free(ground, at, r + 0.4) {
            continue;
        }
        let players = 1 + rng.below(4) as u8;
        let mut s = only(place, players, n, &[(kind, at, Mind::Roam)]);
        let p = s.world_mut().pieces.last_mut().unwrap();
        (p.parts, p.shape) = (parts, sev_sim::cut::shape_of(parts));
        let id = p.id;
        for i in 0..arena.stalls.len() {
            if fallen >> i & 1 == 1 {
                s.world_mut().stalls[i] = Stall::Down { left: 60.0 };
            }
        }
        // From one side, or from all round.
        let (from, wide) = (rng.range(-PI, PI), [0.8, TAU][rng.below(2)]);
        for k in 0..players as usize {
            let far = rng.range(0.75, 2.5);
            let there = at + dir(from + rng.range(-0.5, 0.5) * wide) * far;
            s.world_mut().players[k].pos = geom::collide_on(ground, there, SAMURAI_RADIUS, true, true);
        }
        let (mut announced, mut was, mut firm, mut gone_to) = (None::<Vec2>, at, false, 0.0f32);
        for _ in 0..150 {
            let one = s.world().pieces.iter().find(|p| p.id == id).unwrap().pos;
            let inputs: Vec<_> = s.world().players.iter().map(|p| press((one - p.pos).normalize_or_zero(), None)).collect();
            s.world_mut().players.iter_mut().for_each(|p| (p.shield, p.balance) = (1.0, 3));
            s.step(&inputs);
            let w = s.world();
            let Some(p) = w.pieces.iter().find(|p| p.id == id) else { break };
            let mut fault = |what: String| {
                if faults.len() < 12 {
                    faults.push(format!("{n} {place:?} {kind:?} {:?} {:?} tick {}: {what}", p.shape, p.mind, w.tick));
                }
            };
            if !free(w.ground(), p.pos, r - 0.02) {
                fault(format!("in something hard at {}", p.pos));
            }
            match p.mind {
                Mind::WindUp { t, total, .. } => {
                    // A line says itself where it begins.
                    let line = w.ways.iter().find(|w| w.piece == id).map(|w| w.points[0]);
                    let place = *announced.get_or_insert(line.unwrap_or(p.pos));
                    let gone = p.pos.distance(place);
                    if firm && total - t > STEP_BACK.max(gone / STEP_BACK_SPEED + 2.0 * DT) && p.pos.distance(was) > 1e-4
                        || gone > 1e-4 && kind == ZombieKind::Rammer
                    {
                        fault(format!("moved {:.3} m", p.pos.distance(was)));
                    }
                    gone_to = gone_to.max(gone);
                    firm = t > PLANT - 0.5 * DT;
                    was = p.pos;
                }
                Mind::Strike { attack, t, .. } if t == 0.0 && announced.is_some() => {
                    let place = announced.unwrap();
                    let gone = p.pos.distance(place);
                    blows += 1;
                    pushed += (gone_to > 0.05) as u32;
                    most = most.max(gone_to);
                    if gone > 0.01 && is_charge(attack) {
                        fault(format!("runs {gone:.3} m from where it announced it"));
                    } else if gone > 0.02 {
                        off += 1;
                        furthest = furthest.max(gone);
                        let to = |s: &Samurai| s.pos.distance(p.pos + (place - p.pos).normalize() * 0.14) < r + SAMURAI_RADIUS;
                        alone += !w.players.iter().any(to) as u32;
                    }
                    break;
                }
                _ => (announced, firm, gone_to) = (None, false, 0.0),
            }
        }
    }
    println!("{blows} blows, pushed off before {pushed} of them, by {most:.2} m at the most; {off} struck from up to {furthest:.2} m off, {alone} of them with nobody in between");
    assert!(faults.is_empty() && blows > 500 && pushed > 200, "{faults:#?}");
}

/// Two who push the same one from both sides: neither gets anywhere, neither has the better of it, and it does not matter who is first.
#[test]
fn two_who_push_one_from_both_sides_are_equal() {
    let at = vec2(0.0, 4.0);
    let both = |swapped: bool| {
        let mut s = only(Place::Fair, 2, 5, &[(ZombieKind::Shuffler, at, STILL)]);
        let side = if swapped { -1.0 } else { 1.0 };
        for (k, side) in [side, -side].into_iter().enumerate() {
            s.world_mut().players[k].pos = at - vec2(1.5 * side, 0.0);
        }
        let mut deep = 0.0f32;
        for _ in 0..90 {
            s.step(&[press(vec2(side, 0.0), None), press(vec2(-side, 0.0), None)]);
            deep = deep.max(deepest(&s));
        }
        let w = s.world();
        let it = w.pieces.iter().map(|p| p.pos).min_by(|a, b| a.distance(at).total_cmp(&b.distance(at))).unwrap();
        (w.players[swapped as usize].pos, w.players[!swapped as usize].pos, it, deep)
    };
    let (a, b) = (both(false), both(true));
    println!("{a:?}");
    assert!(a.0.distance(b.0) < 1e-4 && a.1.distance(b.1) < 1e-4 && a.2.distance(b.2) < 1e-4, "{a:?} {b:?}");
    assert!(a.3 < 0.05 && a.2.distance(at) < 0.01 && (a.0 + a.1).distance(at * 2.0) < 0.01, "{a:?}");
}

/// Point 5: a jump goes over legs and what lies about, and not over somebody whole.
#[test]
fn a_jump_goes_over_legs_and_not_over_the_whole() {
    let at = vec2(-4.0, 4.5);
    for (parts, over) in [(Parts::LEGS, true), (Parts::ALL, false), (Parts::ALL.without(Parts::LEGS), false)] {
        let mut s = only(Place::Fair, 1, 5, &[(ZombieKind::Shuffler, at + vec2(1.6, 0.0), STILL)]);
        let p = s.world_mut().pieces.last_mut().unwrap();
        (p.parts, p.shape) = (parts, sev_sim::cut::shape_of(parts));
        let id = p.id;
        s.world_mut().players[0].pos = at;
        s.world_mut().players[0].vel = Vec2::X * RUN_SPEED;
        let (mut deep, mut moved) = (0.0f32, 0.0f32);
        for _ in 0..42 {
            s.step(&[press(Vec2::X, Some(Action::Jump))]);
            deep = deep.max(deepest(&s));
            moved = moved.max(s.world().pieces.iter().find(|p| p.id == id).unwrap().pos.distance(at + vec2(1.6, 0.0)));
        }
        let far = s.world().players[0].pos.x - at.x;
        println!("a jump at {parts:?}: {far:.2} m, {deep:.3} m deep, moved {moved:.2} m");
        assert_eq!(over, far > 3.5, "{far}");
        assert!(deep < 0.05);
    }
}

/// Point 4: single legs, arms and hands hold nobody up. They are kicked aside, and it is told.
#[test]
fn what_lies_about_holds_nobody_up() {
    let at = vec2(-4.0, 4.5);
    let hand = Parts::PALM_L.with(Parts::FINGERS_L);
    for parts in [Parts::LEG_L, Parts::ARM_L.with(hand), Parts::ARM_L, hand] {
        let mut s = only(Place::Fair, 1, 5, &[(ZombieKind::Shuffler, at + vec2(2.0, 0.1), STILL)]);
        let p = s.world_mut().pieces.last_mut().unwrap();
        (p.parts, p.shape) = (parts, sev_sim::cut::shape_of(parts));
        let id = p.id;
        s.world_mut().players[0].pos = at;
        s.world_mut().players[0].vel = Vec2::X * RUN_SPEED;
        let mut told = Vec::new();
        for _ in 0..60 {
            s.step(&[press(Vec2::X, None)]);
            told.extend(s.events().iter().filter(|e| matches!(e, Event::Bumped { .. } | Event::Hurt { .. })).copied());
        }
        let moved = s.world().pieces.iter().find(|p| p.id == id).unwrap().pos - at - vec2(2.0, 0.1);
        println!("{parts:?}: moved {moved}, told {told:?}");
        assert!((s.world().players[0].pos.x - at.x - RUN_SPEED).abs() < 0.01);
        assert!(matches!(told[..], [Event::Bumped { player: 0, piece, rolled: false, .. }] if piece == id), "{told:?}");
        assert!((0.08..0.6).contains(&moved.length()), "{moved}");
    }
}

/// A hand that is kicked aside on the way does not keep the bump into somebody right after it from being told. The other way round the kick is not.
#[test]
fn a_kick_takes_nothing_from_a_bump() {
    let at = vec2(-4.0, 4.5);
    let hand = Parts::PALM_L.with(Parts::FINGERS_L);
    for (first, second, want) in [(hand, Parts::ALL, 2), (hand, Parts::ALL.without(Parts::LEGS), 2), (Parts::ALL, hand, 1), (hand, hand, 1)]
    {
        let mut s = only(
            Place::Fair,
            1,
            5,
            &[(ZombieKind::Shuffler, at + vec2(1.4, 0.1), STILL), (ZombieKind::Shuffler, at + vec2(1.9, -0.1), STILL)],
        );
        for (p, parts) in s.world_mut().pieces.iter_mut().rev().take(2).zip([second, first]) {
            (p.parts, p.shape) = (parts, sev_sim::cut::shape_of(parts));
        }
        s.world_mut().players[0].pos = at;
        s.world_mut().players[0].vel = Vec2::X * RUN_SPEED;
        let mut told = Vec::new();
        for tick in 0..24 {
            s.step(&[press(Vec2::X, None)]);
            told.extend(s.events().iter().filter(|e| matches!(e, Event::Bumped { .. })).map(|e| (tick, *e)));
        }
        println!("{first:?}, then {second:?}: {told:?}");
        assert_eq!(told.len(), want, "{first:?}, then {second:?}: {told:?}");
    }
}

/// With nobody near it is the very same as without this rule, and it does not matter in which order the bodies are named.
#[test]
fn the_step_among_bodies_is_one_pure_function() {
    let (mut rng, mut tried, mut touched) = (Rng::new(9), 0, 0);
    for seed in 0..12 {
        let place = Place::ALL[seed % 2];
        let mut s = sim_in(place, 1, Scenario::Stress, seed as u64);
        let (mut hands, mut was) = (Rng::new(seed as u64), PlayerInput::default());
        for _ in 0..20 * TICK_HZ {
            let input = random_input(&mut hands, &mut was);
            let (w, ground) = (s.world(), s.world().ground());
            let me = &w.players[0];
            let mut bodies: Vec<Body> = w.pieces.iter().filter_map(|p| Body::of(p, ground.arena)).collect();
            let near = bodies.iter().filter(|b| b.pos.distance(me.pos) < BODIES_NEAR).copied().collect::<Vec<_>>();
            let go = |bodies: &mut [Body]| {
                let (mut one, mut told) = (me.clone(), Vec::new());
                step_among(&mut one, &input, ground, bodies, &mut told, 0);
                (one, told)
            };
            let (mut a, mut b, mut c) = (near.clone(), near.clone(), near.clone());
            for i in (1..b.len()).rev() {
                b.swap(i, rng.below(i + 1));
            }
            let first = go(&mut a);
            assert_eq!(first, go(&mut b));
            assert_eq!(a, b);
            // Those who are further off make no difference.
            assert_eq!(first, go(&mut bodies));
            let touches = |b: &Body| b.pos.distance(me.pos) < sev_sim::cut::radius_of(b.shape) + SAMURAI_RADIUS + 0.2;
            if !near.iter().any(touches) {
                let (mut alone, mut told) = (me.clone(), Vec::new());
                step_samurai(&mut alone, &input, ground, &mut told, 0);
                assert_eq!(first, (alone, told));
                tried += 1;
            } else {
                touched += 1;
            }
            c.clear();
            s.step(&[input]);
        }
    }
    println!("{tried} ticks with nobody in reach, {touched} with somebody");
    assert!(tried > 1000 && touched > 1000);
}

/// A crowd that presses one to four samurai into a corner, one of them down as soon as there are two: nobody is in anybody nor in a wall, whatever they do.
#[test]
fn a_crowd_squeezes_them_into_a_corner() {
    let mut rng = Rng::new(9);
    let (mut touching, mut over, mut deep, mut stride) = (0u32, 0u32, 0.0f32, 0.0f32);
    let mut room = Room::default();
    for place in [Place::Fair, Place::Bath] {
        let (_, corners) = places(place);
        for n in 0..120u64 {
            let (at, into) = corners[rng.below(corners.len())];
            let mut whom = Vec::new();
            while whom.len() < 10 {
                let there = at + dir(rng.range(-PI, PI)) * rng.range(0.8, 4.0);
                if geom::is_free(Arena::of(place), there, RADIUS_BODY) {
                    // No more of them than are ever on their feet, and no huggers, of whom there are two at the most.
                    let rammer = whom.len() < 2 && n % 3 == 0;
                    whom.push((if rammer { ZombieKind::Rammer } else { KINDS[[0, 1, 2, 4, 6, 7][rng.below(6)]] }, there, Mind::Roam));
                }
            }
            let players = 1 + (n % 4) as u8;
            let mut s = only(place, players, n, &whom);
            let mut hands = vec![(Rng::new(n), PlayerInput::default()); players as usize];
            s.world_mut().players.iter_mut().for_each(|p| p.pos = at);
            for t in 0..12 * TICK_HZ {
                for (k, p) in s.world_mut().players.iter_mut().enumerate() {
                    if k == 1 {
                        (p.balance, p.stance) = (0, Stance::Down { t: 1.0 });
                    } else {
                        p.balance = 3;
                    }
                }
                let how = n / 4 % 4;
                let inputs: Vec<PlayerInput> = hands
                    .iter_mut()
                    .map(|(rng, was)| match how {
                        0 => PlayerInput::default(),
                        1 => press(into, None),
                        2 => PlayerInput { mv: -into, action: Some(Action::Roll), action_num: t / 40 + 1 },
                        _ => random_input(rng, was),
                    })
                    .collect();
                let was: Vec<Vec2> = s.world().players.iter().map(|p| p.pos).collect();
                s.step(&inputs);
                check_world(&s);
                room.see(&s);
                for (_, _, d) in overlaps(s.world()) {
                    (touching, over, deep) = (touching + 1, over + (d > 0.05) as u32, deep.max(d));
                }
                for (p, was) in s.world().players.iter().zip(&was) {
                    stride = stride.max(p.pos.distance(*was));
                }
            }
        }
    }
    println!("in corners: {touching} ticks of touching, {over} over 5 cm, deepest {deep:.3} m, longest stride {stride:.2} m");
    println!("  {room:?}");
    assert!(touching > 1000 && deep <= 0.10 && over * 100 <= touching, "{touching} {over} {deep}");
    assert!(room.over[0] > 50 && room.faults().is_empty(), "{:#?}", room.faults());
}

/// A Rammer in a narrow place: nobody gets through it, by running or by rolling, and nobody is hurt by trying.
#[test]
fn a_rammer_in_a_doorway_is_a_closed_door() {
    let mut doors = 0;
    for place in Place::ALL {
        let arena = Arena::of(place);
        let (lo, hi) = (arena.bounds.min, arena.bounds.max);
        for (x, y) in (0..160).flat_map(|x| (0..120).map(move |y| (x, y))) {
            let at = lo + (hi - lo) * vec2(x as f32 / 160.0, y as f32 / 120.0);
            for way in [Vec2::X, Vec2::Y] {
                let shut =
                    |side: f32| [-0.4, -0.2, 0.0, 0.2, 0.4].iter().all(|k| !geom::is_free(arena, at + way.perp() * side + way * *k, 0.1));
                let from = at - way * 1.6;
                let clear = [from, at + way * 1.6, at].iter().all(|p| geom::is_free(arena, *p, 0.5));
                if !clear || !shut(1.05) || !shut(-1.05) {
                    continue;
                }
                // Not where it does not stand of itself.
                let mut s = only(place, 1, 5, &[(ZombieKind::Rammer, at, STILL)]);
                s.world_mut().players[0].pos = far_off(place, at);
                (0..30).for_each(|_| s.step(&[PlayerInput::default()]));
                if s.world().pieces.iter().any(|p| p.kind == ZombieKind::Rammer && p.pos != at) {
                    continue;
                }
                doors += 1;
                for action in [None, Some(Action::Roll)] {
                    let mut s = only(place, 1, 5, &[(ZombieKind::Rammer, at, STILL)]);
                    s.world_mut().players[0].pos = from;
                    let balance = s.world().players[0].balance;
                    for _ in 0..90 {
                        s.step(&[press(way, action)]);
                        check_world(&s);
                        assert!(deepest(&s) <= 0.05, "{} m in it at {at}", deepest(&s));
                    }
                    let w = s.world();
                    assert!((w.players[0].pos - at).dot(way) < 0.0, "through it at {at}: {}", w.players[0].pos);
                    let it = w.pieces.iter().find(|p| p.kind == ZombieKind::Rammer).unwrap();
                    assert!(it.pos.distance(at) < 0.01 && w.players[0].balance == balance, "{} at {at}", it.pos);
                }
            }
        }
    }
    println!("{doors} doorways");
    assert!(doors > 1);
}

/// Two who roll into the same one in the same tick, side by side or from both sides: each loses the same by it, whichever seat they have.
#[test]
fn two_who_roll_into_one_lose_the_same() {
    let at = vec2(0.0, 4.0);
    for (a, b) in [(vec2(-1.2, 0.0), vec2(1.2, 0.0)), (vec2(-1.2, 0.2), vec2(-1.2, -0.2))] {
        let both = |from: [Vec2; 2]| {
            let mut s = only(Place::Fair, 2, 5, &[(ZombieKind::Shuffler, at, STILL)]);
            for (p, from) in s.world_mut().players.iter_mut().zip(from) {
                p.pos = at + from;
            }
            let ways = from.map(|f| vec2(-f.x.signum(), 0.0));
            for _ in 0..24 {
                s.step(&ways.map(|w| press(w, Some(Action::Roll))));
            }
            [0, 1].map(|k| s.world().players[k].pos - at)
        };
        let (one, other) = (both([a, b]), both([b, a]));
        println!("{one:?} {other:?}");
        assert!(one[0].distance(other[1]) < 1e-4 && one[1].distance(other[0]) < 1e-4, "{one:?} {other:?}");
        assert!(((one[0].x - a.x).abs() - (one[1].x - b.x).abs()).abs() < 0.02, "{one:?}");
    }
}

/// What travels is in hundredths.
#[test]
fn a_bump_is_told_in_hundredths() {
    let bump = Event::Bumped { player: 0, piece: 1, at: vec2(1.23456, -7.00499), hard: 2.5678, rolled: false };
    let told = bump.as_told();
    assert_eq!(told, Event::Bumped { player: 0, piece: 1, at: vec2(1.23, -7.0), hard: 2.57, rolled: false });
}

/// Whether this place is on a line or in a circle that is announced or being run: where the body that runs it would touch them.
fn is_marked(w: &World, at: Vec2) -> bool {
    let line = |way: &Way| {
        let r = w.pieces.iter().find(|p| p.id == way.piece).map_or(0.0, |p| sev_sim::cut::radius_of(p.shape) + SAMURAI_RADIUS);
        way.points[..way.count as usize].windows(2).any(|l| {
            let along = l[1] - l[0];
            let share = ((at - l[0]).dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (l[0] + along * share).distance(at) < way.half.max(r)
        })
    };
    w.ways.iter().any(line) || w.circles.iter().any(|c| c.at.distance(at) < c.radius)
}

/// A samurai in a corner in front of a Rammer that stands firm, with two ways out of it, and a Sprinter that is about to run across one of the two. They are
/// put on the other one: on no line and in no circle that is announced, if there is any such place within reach.
#[test]
fn room_is_made_where_nothing_is_about_to_strike() {
    let (tried, marked, _) = pressed_out_of_corners(true);
    assert!(tried > 20 && marked.is_empty(), "{tried} {marked:#?}");
}

/// The same, but it is about to run at them: they stand on its line already. That does not count, and they are put in the nearest place there is.
#[test]
fn whoever_stands_on_a_line_is_not_moved_far_to_get_off_it() {
    let (tried, marked, far) = pressed_out_of_corners(false);
    // In most corners that is on the line still.
    assert!(tried > 20 && far.is_empty() && 2 * marked.len() > tried as usize, "{tried} {} {far:#?}", marked.len());
}

/// How many were put elsewhere, those of them on a line, and those further off than they had to be.
fn pressed_out_of_corners(across: bool) -> (u32, Vec<String>, Vec<String>) {
    let (mut tried, mut marked, mut bare, mut most) = (0, Vec::new(), 0, 0.0f32);
    let mut far = Vec::new();
    for place in [Place::Fair, Place::Bath] {
        let arena = Arena::of(place);
        for (n, (at, into)) in places(place).1.into_iter().enumerate().step_by(3) {
            for side in [Vec2::X, Vec2::Y] {
                // Along one of the two walls, towards the corner; or towards that wall, where the way out along it is.
                let wall = (side * into).normalize();
                let (way, past) = if across { ((into - side * into).normalize(), at - wall) } else { (wall, at) };
                let from = past - way * 4.0;
                let firm = at - into * 0.35;
                if ![from, past - way * 2.0, firm].iter().all(|p| geom::is_free(arena, *p, RADIUS_BODY - 0.05)) {
                    continue;
                }
                let blow = Mind::WindUp { attack: AttackKind::Swat, t: 0.0, total: 1e9 };
                let dash = Mind::WindUp { attack: AttackKind::Dash, t: 0.0, total: 1e9 };
                let mut s = only(place, 1, n as u64, &[(ZombieKind::Rammer, firm, blow), (ZombieKind::Sprinter, from, dash)]);
                let runner = s.world_mut().pieces.last_mut().unwrap();
                (runner.aim, runner.yaw) = (yaw_of(way), yaw_of(way));
                s.world_mut().players[0].pos = at;
                s.step(&[PlayerInput::default()]);
                let (w, moved) = (s.world(), s.made_room()[0]);
                let me = &w.players[0];
                // Is there a place at all, a little clearer than it has to be, with nothing hard in between?
                let clear = |to: Vec2, unmarked: bool| {
                    let bodies = w.pieces.iter().all(|p| p.pos.distance(to) > TOUCH);
                    let open = (0..=20).all(|k| geom::is_free(arena, at.lerp(to, k as f32 / 20.0), 0.1));
                    bodies && open && geom::is_free(arena, to, SAMURAI_RADIUS + 0.02) && !(unmarked && is_marked(w, to))
                };
                let nearest = |unmarked: bool| {
                    let near = |r: &i32| (0..48).any(|k| clear(at + dir(k as f32 * TAU / 48.0) * 0.05 * *r as f32, unmarked));
                    (1..=24).find(near).map(|r| 0.05 * r as f32)
                };
                let Some(near) = nearest(across).filter(|_| moved > FAR_ENOUGH) else { continue };
                if moved > near + 0.1 {
                    far.push(format!("{place:?} from {at} to {}, {moved:.2} m where {near:.2} would do", me.pos));
                }
                tried += 1;
                most = most.max(moved);
                bare += (me.shield < 0.2 - 1e-4) as u32;
                if is_marked(w, me.pos) {
                    marked.push(format!("{place:?} from {at} to {}, {moved:.2} m", me.pos));
                }
            }
        }
    }
    let (on, further) = (marked.len(), far.len());
    println!("across {across}: {tried} put elsewhere, {on} of them on a line, {further} further than need be, {bare} without a shield, {most:.2} m at the most");
    assert!(bare == 0 && most <= 1.3 + 1e-3, "{bare} {most}");
    (tried, marked, far)
}

/// Where there is no gap within 1.3 m, since all round them wind up, those make way: and are back where they announced it when they strike.
#[test]
fn whoever_only_winds_up_makes_way_where_there_is_no_gap() {
    let (mut tried, mut back) = (0, 0);
    for place in [Place::Fair, Place::Bath] {
        for (n, (at, into)) in places(place).1.into_iter().enumerate() {
            // They have planted their feet already, and have time to step back.
            let planted = Mind::WindUp { attack: AttackKind::Swat, t: PLANT, total: 0.6 + PLANT };
            // One that nobody moves, on top of them, and the whole corner behind it full of others.
            let mut whom = vec![(ZombieKind::Rammer, at - into * 0.35, Mind::WindUp { attack: AttackKind::Swat, t: 0.0, total: 1e9 })];
            for (x, y) in (-6..=6).flat_map(|x| (-6..=6).map(move |y| (x, y))) {
                let there = at + vec2(x as f32, y as f32) * 0.45;
                let clear = whom.iter().all(|w| w.1.distance(there) > 0.4) && there.distance(at) > TOUCH;
                if clear && there.distance(at) < 2.8 && geom::is_free(Arena::of(place), there, RADIUS_BODY) {
                    whom.push((ZombieKind::Boxer, there, planted));
                }
            }
            let mut s = only(place, 1, n as u64, &whom);
            s.world_mut().players[0].pos = at;
            let blows: Vec<(PieceId, Vec2)> =
                s.world().pieces.iter().filter(|p| p.kind == ZombieKind::Boxer).map(|p| (p.id, p.pos)).collect();
            s.step(&[PlayerInput::default()]);
            let of = |s: &Sim, id: PieceId| s.world().pieces.iter().find(|p| p.id == id).cloned().unwrap();
            let moved: Vec<_> = blows.iter().filter(|b| of(&s, b.0).pos.distance(b.1) > 0.05).collect();
            assert!(deepest(&s) <= 0.05 && s.made_room()[0] <= 1.3 + 1e-3, "{place:?} {at}: {} m deep, {:?}", deepest(&s), s.made_room());
            if moved.is_empty() {
                continue;
            }
            tried += 1;
            // Then the samurai is gone.
            s.world_mut().players[0].pos = far_off(place, at);
            for _ in 0..40 {
                s.step(&[PlayerInput::default()]);
                let struck = |e: &Event| matches!(*e, Event::Strike { piece, .. } if moved.iter().any(|m| m.0 == piece));
                for e in s.events().iter().filter(|e| struck(e)) {
                    let Event::Strike { piece, .. } = *e else { unreachable!() };
                    let from = moved.iter().find(|m| m.0 == piece).unwrap().1;
                    let off = of(&s, piece).pos.distance(from);
                    assert!(off < 0.02, "{place:?} {at}: strikes {off} m from where it announced it");
                    back += 1;
                }
            }
        }
    }
    println!("in {tried} corners somebody who wound up made way, {back} of them struck from their place");
    assert!(tried > 10 && back >= tried);
}

/// Whoever is shouldered aside as they strike takes the blow along: whoever has rolled through where it began is not hurt by an arm that is elsewhere by
/// then. Anybody whom that arm does touch is.
#[test]
fn a_blow_goes_with_the_body_that_is_shouldered_aside() {
    let mut rng = Rng::new(8133);
    let blows = [(ZombieKind::Shuffler, Parts::ALL, AttackKind::Swat), (ZombieKind::Boxer, Parts::ALL, AttackKind::Jab)];
    let mut red = Vec::new();
    for (kind, parts, attack) in blows {
        let (mut hits, mut shouldered) = (Vec::new(), 0);
        for n in 0..40_000u64 {
            let place = Place::ALL[n as usize % 2];
            let arena = Arena::of(place);
            let (lo, hi) = (arena.bounds.min, arena.bounds.max);
            let from = vec2(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
            let (aim, way) = (rng.range(-PI, PI), rng.range(-PI, PI));
            let (off, side, left) = (rng.range(1.2, ROLL_SPEED * ROLL_TIME), rng.range(-0.6, 0.6), rng.range(ROLL_TIME - 0.2, ROLL_TIME));
            let me = from - dir(way) * off + geom::left(way) * side;
            let bait = from + dir(aim) * 0.9;
            let open =
                geom::is_free(arena, from, 1.5) && geom::is_free(arena, me, SAMURAI_RADIUS) && geom::is_free(arena, bait, SAMURAI_RADIUS);
            if !open {
                continue;
            }
            let mut s = only(place, 1, n, &[(kind, from, Mind::Roam)]);
            let p = s.world_mut().pieces.last_mut().unwrap();
            (p.parts, p.shape, p.aim, p.yaw) = (parts, sev_sim::cut::shape_of(parts), aim, aim);
            let id = p.id;
            let winds = |s: &Sim| match s.world().pieces.iter().find(|p| p.id == id).map(|p| p.mind) {
                Some(Mind::WindUp { attack: with, t, total }) if with == attack => Some(total - t),
                _ => None,
            };
            // It winds up for somebody close by, and then somebody rolls through where it stands.
            for _ in 0..90 {
                if winds(&s).is_some_and(|l| l <= left) {
                    break;
                }
                s.world_mut().players[0].pos = bait;
                s.step(&[PlayerInput::default()]);
            }
            if winds(&s).is_none() {
                continue;
            }
            let at = s.world().pieces.iter().find(|p| p.id == id).unwrap().pos;
            s.world_mut().players[0].pos = me + at - from;
            let mut touches = touch::Touches::default();
            for k in 0..60 {
                s.step(&[press(if k == 0 { dir(way) } else { Vec2::ZERO }, Some(Action::Roll))]);
                touches.tick(s.world(), s.events());
            }
            shouldered += touches.shouldered;
            hits.extend(touches.hits.into_iter().filter(|h| h.piece == id));
        }
        println!("{kind:?} {attack:?}: {shouldered} shouldered aside as they struck; {}", touch::told(&hits));
        let missed = hits.iter().filter(|h| !h.touched).count();
        // It has to have happened, and right hits have to stay.
        if shouldered < 1_000 || hits.len() < 20 || missed > 0 {
            red.push(format!(
                "{kind:?} {attack:?}: {missed} of {} hurt by an arm that did not touch them, {shouldered} shouldered",
                hits.len()
            ));
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}

/// Only what touches hurts, and a fist that comes with a leap gets no further than the arm that it is on: also where something holds the body up. Nobody is
/// hit further in front of it than by one whose way is free.
#[test]
fn a_blow_reaches_no_further_when_the_body_is_held_up() {
    let mut rng = Rng::new(31);
    let blows = [
        (ZombieKind::Boxer, Parts::ALL, AttackKind::Jab, JAB, JAB_LANE.0),
        (ZombieKind::Hugger, Parts::ALL, AttackKind::Hug, HUG, HUG_LANE.0),
        (ZombieKind::Boxer, Parts::PALM_L.with(Parts::FINGERS_L), AttackKind::GlovePunch, GLOVE_PUNCH, GLOVE_LANE.0),
    ];
    for (kind, parts, attack, timing, long) in blows {
        let (mut hits, mut held, mut far, mut most) = (0, 0, 0, 0.0f32);
        for n in 0..12_000u64 {
            let place = Place::ALL[n as usize % 2];
            let arena = Arena::of(place);
            let (lo, hi) = (arena.bounds.min, arena.bounds.max);
            let from = vec2(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
            let (aim, ahead, side) = (rng.range(-PI, PI), rng.range(1.0, long + 0.15), rng.range(-0.6, 0.6));
            let bait = from + dir(aim) * 0.9;
            // Something is near that can hold it up.
            let low = arena.barriers.iter().any(|b| from.distance(from.clamp(b.min, b.max)) < 1.5);
            let near = low || !geom::is_free(arena, from + dir(aim) * 0.8, 0.5);
            if !near || !geom::is_free(arena, from, RADIUS_BODY) || !geom::is_free(arena, bait, SAMURAI_RADIUS) {
                continue;
            }
            let mut s = only(place, 1, n, &[(kind, from, Mind::Roam)]);
            let p = s.world_mut().pieces.last_mut().unwrap();
            (p.parts, p.shape, p.aim, p.yaw) = (parts, sev_sim::cut::shape_of(parts), aim, aim);
            let id = p.id;
            let mind = |s: &Sim| s.world().pieces.iter().find(|p| p.id == id).map(|p| (p.mind, p.pos, p.aim));
            // It winds up for somebody close by, and they step to where they are to be hit as it is about to strike.
            let (mut from, mut me) = (from, None);
            for _ in 0..90 {
                s.world_mut().players[0].pos = bait;
                s.step(&[PlayerInput::default()]);
                if let Some((Mind::WindUp { t, total, .. }, at, aim)) = mind(&s) {
                    if total - t < 2.5 * DT {
                        (from, me) = (at, Some((at + dir(aim) * ahead + geom::left(aim) * side, aim)));
                        break;
                    }
                }
            }
            let Some((me, aim)) = me.filter(|m| geom::is_free(arena, m.0, SAMURAI_RADIUS)) else { continue };
            for _ in 0..30 {
                s.world_mut().players[0].pos = me;
                s.step(&[PlayerInput::default()]);
                let Some(p) = s.world().pieces.iter().find(|p| p.id == id) else { break };
                if !s.events().iter().any(|e| matches!(e, Event::Hurt { piece, .. } if *piece == id)) {
                    continue;
                }
                let Mind::Strike { attack: with, t, total } = p.mind else { panic!("hurt by {:?}", p.mind) };
                assert_eq!(with, attack);
                let went = (p.pos - from).dot(dir(aim));
                // How far in front of the body its fist is at this moment, if nothing has held it up.
                let reach = (long * ((t + 3.0 * DT) / total).min(1.0) + HIT_PAD).min(long + HIT_PAD) - timing.travel * t / total;
                let along = (s.world().players[0].pos - p.pos).dot(dir(aim));
                let touches = p.pos.distance(s.world().players[0].pos) < sev_sim::cut::radius_of(p.shape) + SAMURAI_RADIUS;
                hits += 1;
                held += (went < timing.travel * t / total - 0.05) as u32;
                far += (along > reach + 2e-3 && !touches) as u32;
                most = most.max(along - reach);
                break;
            }
        }
        println!("{kind:?} {attack:?}: {hits} hurt, {held} of them by one held up, {far} further off than its arm is long, by {most:.2} m at the most");
        assert!(hits > 100 && far == 0, "{kind:?} {attack:?}: {far} of {hits} by {most} m");
    }
}
