//! Counts what the marks of the game ask about, in whole runs by scripted players: one line of figures a run, for a table.
//! `cargo run --release -p sev-sim --example count -- night fair 2 100 [first seed] > night_fair_2.csv`; night or endless, place, samurai, runs.
//! An endless run ends after ten minutes at the latest. SEV_HANDS says on how many threads, two by default. What it sums up goes to the other output.

use glam::Vec2;
use sev_sim::bot::Bot;
use sev_sim::cut::{choose_seam, radius_of, Outcome};
use sev_sim::geom::{self, left, yaw_of};
use sev_sim::tune::*;
use sev_sim::*;
use std::collections::BTreeMap;

#[path = "../tests/common/mod.rs"]
mod common;
use common::touch::{self, Hit, Pushed, Touches};
use common::{overlaps, Waiting, Waits};

const HEAD: &str = "place,mode,samurai,seed,seconds,ended,most_pieces,times_over_160,seconds_over_160,ticks_over_180,crumbled_floor,crumbled_ceiling,\
crumbled_within_2s,cuts_left_out,strokes_that_cut,strokes_for_nothing,rows_of_10,rows_of_20,longest_row,nobody_new_with_room,nobody_new_held,nobody_up,nobody_up_held,blows_in_vain_with_room,\
off_line_m,hurt,hurt_without_touch,wrong,heaps,heaps_over_10s,heaps_over_20s,slowest_heap,most_up,most_heads,most_small,nobody_up_first_act,ticks_touching,ticks_over_5cm,ticks_over_10cm,deepest,\
from_behind,behind_while_pushing,longest_stride,hurt_by_shuffler,hurt_by_sprinter,hurt_by_rammer,rammers_came,hurt_not_touched_as_drawn,hurt_not_from_where_it_began,after_a_roll_by_one_moved,after_a_roll_not_touched,\
unwarned_moved_by_whom_it_hurts,unwarned_moved_by_a_partner,unwarned_moved_by_nobody,first_wrong";

#[derive(Default, Clone)]
struct Run {
    seed: u64,
    secs: f32,
    ended: &'static str,
    pieces: usize,
    over_160: (usize, u32),
    over_180: u32,
    crumbled: [usize; 2],
    too_soon: usize,
    left_out: usize,
    strokes: [usize; 2],
    rows: [usize; 2],
    longest_row: usize,
    waits: Waits,
    /// The longest with nobody on their feet in the first act of a night.
    quiet: f32,
    in_vain: f32,
    off_line: f32,
    hurt: usize,
    /// By Shufflers, Sprinters and Rammers, whatever is left of them. And how many Rammers came.
    by: [usize; 3],
    rammers: usize,
    untouched: usize,
    hits: Vec<Hit>,
    blows: Vec<touch::Blow>,
    wrong: usize,
    first_wrong: String,
    heaps: Vec<f32>,
    up: usize,
    heads: usize,
    small: usize,
    /// Ticks in which a samurai touches somebody whole or a torso, those deeper than 5 cm and 10 cm, and the deepest.
    touching: [usize; 3],
    deepest: f32,
    /// Hurts by somebody behind them, and those of them while they were running at somebody else.
    behind: [usize; 2],
    /// The furthest that a samurai has moved in a tick.
    stride: f32,
}

fn small(p: &Piece) -> bool {
    !matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs)
}

/// Whether the blade that knocked this away would have cut it with nobody else about.
fn could_cut(p: &Piece, s: &Samurai) -> bool {
    let (swing, axis) = match s.stance {
        Stance::Slash { swing, centre, .. } => {
            let way = if matches!(swing, Swing::Left | Swing::UpLeft | Swing::DownLeft) { 1.0 } else { -1.0 };
            (Some(swing), left(centre) * way)
        }
        Stance::Spin { clockwise, .. } => (None, left(yaw_of((p.pos - s.pos).normalize_or_zero())) * if clockwise { -1.0 } else { 1.0 }),
        _ => return false,
    };
    matches!(choose_seam(p.kind, p.parts, swing, p.pos, p.yaw, axis), Outcome::Cut { .. })
}

/// What may never be, in one tick.
fn wrong_with(s: &Sim, came: usize) -> Option<String> {
    let (w, arena) = (s.world(), Arena::of(s.config().place));
    let mut sum: BTreeMap<PieceId, u16> = BTreeMap::new();
    for p in &w.pieces {
        let mask = sum.entry(p.origin).or_default();
        if *mask & p.parts.singly().0 != 0 {
            return Some(format!("a part twice: {:?} {:?}", p.kind, p.shape));
        }
        *mask |= p.parts.singly().0;
        // As `second.rs` has it: what flies or swims may be over the water and over its edge, nobody else.
        let off = arena.pools.iter().map(|o| p.pos.distance(p.pos.clamp(o.min, o.max))).fold(f32::MAX, f32::min);
        let may = matches!(p.mind, Mind::Tumble { .. } | Mind::Away { .. }) || p.y > 0.0 || p.vy > 0.0;
        let wet = off < radius_of(p.shape) - 0.02 && may && p.shape != Shape::Whole;
        if !p.pos.is_finite() || !p.vel.is_finite() || !wet && !geom::is_free(arena, p.pos, radius_of(p.shape) - 0.02) {
            return Some(format!("in a wall: {:?} {:?} {:?} at {}", p.kind, p.shape, p.mind, p.pos));
        }
    }
    if let Some(p) = w.players.iter().find(|p| !p.pos.is_finite() || !geom::is_free(arena, p.pos, SAMURAI_RADIUS - 0.02)) {
        return Some(format!("a samurai in a wall at {}", p.pos));
    }
    if let Some((origin, mask)) = sum.iter().find(|(id, mask)| *mask ^ s.crumbled(**id).singly().0 != Parts::ALL.singly().0) {
        return Some(format!("zombie {origin} does not add up: {mask:b} and {:b}", s.crumbled(*origin).singly().0));
    }
    (sum.len() != came).then(|| format!("{} zombies of {came}", sum.len()))
}

fn play(place: Place, scenario: Scenario, players: u8, seed: u64) -> (Run, u64) {
    let mut s = Sim::new(RunConfig { seed, players, place, scenario, ..RunConfig::default() });
    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
    let mut r = Run { seed, ..Run::default() };
    let many = many(players as usize);
    let (mut came, mut digest) = (0, 0xcbf2_9ce4_8422_2325u64);
    let mut before: BTreeMap<PieceId, Piece> = BTreeMap::new();
    let (mut cut_at, mut out_at): (BTreeMap<PieceId, u32>, BTreeMap<PieceId, u32>) = Default::default();
    let (mut stroke, mut row) = ([(0usize, 0usize); MAX_PLAYERS], [0usize; MAX_PLAYERS]);
    let mut heap: [Option<(u32, Vec2)>; MAX_PLAYERS] = [None; MAX_PLAYERS];
    let (mut changed, mut first_blow, mut roomless, mut was_over) = (0u32, None::<u32>, 0u32, false);
    let mut waiting = Waiting::default();
    let mut touches = Touches::default();
    let mut pushed_at = [None::<u32>; MAX_PLAYERS];
    while s.world().over.is_none() && s.world().tick < 600 * TICK_HZ {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
        let then = s.world().players.clone();
        s.step(&inputs);
        let (w, tick) = (s.world(), s.world().tick);
        touches.tick(w, s.events());
        for (me, was) in w.players.iter().zip(&then) {
            r.stride = r.stride.max(me.pos.distance(was.pos));
        }
        for (_, _, deep) in overlaps(w) {
            r.touching[0] += 1;
            r.touching[1] += (deep > 0.05) as usize;
            r.touching[2] += (deep > 0.10) as usize;
            r.deepest = r.deepest.max(deep);
        }
        for e in s.events() {
            let Event::Hurt { player, piece, .. } = *e else { continue };
            let (k, was) = (player as usize, &then[player as usize]);
            let Some(p) = w.pieces.iter().find(|p| p.id == piece) else { continue };
            if (p.pos - was.pos).dot(geom::dir(was.yaw)) < 0.0 {
                r.behind[0] += 1;
                r.behind[1] += pushed_at[k].is_some_and(|t| tick - t <= 18) as usize;
            }
        }
        for (k, me) in w.players.iter().enumerate() {
            let ahead = |p: &Piece| (p.pos - me.pos).dot(inputs[k].mv) > 0.5 * p.pos.distance(me.pos);
            let body = |p: &&Piece| matches!(p.shape, Shape::Whole | Shape::Upper) && p.pos.distance(me.pos) < 0.8 && ahead(p);
            if w.pieces.iter().any(|p| body(&p)) {
                pushed_at[k] = Some(tick);
            }
        }
        came += s.events().iter().filter(|e| matches!(e, Event::Arrive { piece, .. } if !before.contains_key(piece))).count();
        if let Some(what) = wrong_with(&s, came) {
            r.wrong += 1;
            if r.wrong == 1 {
                r.first_wrong = format!("tick {tick}: {}", what.replace(',', ";"));
            }
        }
        // The first act of a night is meant to be quiet: its waits are told apart and judged by nobody.
        let waits = waiting.see(&s);
        if scenario == Scenario::Night && s.world().score.ticks < (ACTS[1] * TICK_HZ as f32) as u32 {
            r.quiet = r.quiet.max(waits.bare);
        } else {
            r.waits.most(waits);
        }
        // How many there are.
        let up = w.pieces.iter().filter(|p| p.shape == Shape::Whole).count();
        let heads = w.pieces.iter().filter(|p| p.parts.has(Parts::HEAD_TORSO)).count();
        let lie = w.pieces.iter().filter(|p| small(p)).count();
        (r.up, r.heads, r.small) = (r.up.max(up), r.heads.max(heads), r.small.max(lie));
        r.pieces = r.pieces.max(w.pieces.len());
        let over = w.pieces.len() > 160;
        r.over_160 = (r.over_160.0 + (over && !was_over) as usize, r.over_160.1 + over as u32);
        was_over = over;
        r.over_180 += (w.pieces.len() > CEILING) as u32;
        if up >= many.wholes {
            roomless = tick;
        }
        // Lines.
        for p in &w.pieces {
            let there =
                charge_of(p, w.ground()).map(|c| c.path.at(c.gone).0).or_else(|| ram_of(p, w.ground()).map(|c| c.path.at(c.gone).0));
            if let (Some(there), Mind::Strike { .. }) = (there, p.mind) {
                r.off_line = r.off_line.max(there.distance(p.pos));
            }
        }
        // Strokes, cuts and what comes of them.
        let mut there = before.len();
        let mut any = false;
        let mut cut_now: Vec<PieceId> = Vec::new();
        for e in s.events() {
            digest = format!("{e:?}").bytes().fold(digest, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
            match *e {
                Event::SwingStart { player, .. } => {
                    let k = player as usize;
                    match stroke[k] {
                        (0, 0) => {}
                        (0, _) => {
                            (row[k], r.strokes[1]) = (row[k] + 1, r.strokes[1] + 1);
                            r.rows[0] += (row[k] == 10) as usize;
                            r.rows[1] += (row[k] == 20) as usize;
                            r.longest_row = r.longest_row.max(row[k]);
                        }
                        _ => (row[k], r.strokes[0]) = (0, r.strokes[0] + 1),
                    }
                    stroke[k] = (0, 0);
                }
                Event::Cut { player, kept, loose, .. } => {
                    stroke[player as usize].0 += 1;
                    cut_at.extend([(kept, tick), (loose, tick)]);
                    cut_now.extend([kept, loose]);
                    (any, there) = (true, there + 1);
                }
                Event::Bat { player, piece, .. } => {
                    stroke[player as usize].1 += 1;
                    first_blow = first_blow.or(Some(tick));
                    // As it was when the blade met it: another may have cut it in this very tick.
                    let then = if cut_now.contains(&piece) { w.pieces.iter().find(|p| p.id == piece) } else { before.get(&piece) };
                    r.left_out += then.is_some_and(|p| could_cut(p, &w.players[player as usize])) as usize;
                }
                Event::Joined { .. } => {
                    any = true;
                    there = there.saturating_sub(1);
                }
                Event::Arrive { piece, kind, .. } => {
                    any = true;
                    r.rammers += (kind == ZombieKind::Rammer) as usize;
                    there += !before.contains_key(&piece) as usize;
                }
                Event::Crumbled { piece, .. } => {
                    any = true;
                    r.crumbled[(there > CEILING) as usize] += 1;
                    there -= 1;
                    let lately = |at: &BTreeMap<PieceId, u32>| at.get(&piece).is_some_and(|t| tick - t < 2 * TICK_HZ);
                    r.too_soon += (lately(&cut_at) || lately(&out_at)) as usize;
                }
                Event::Hurt { player, piece, .. } | Event::Tripped { player, piece } => {
                    r.hurt += 1;
                    match w.pieces.iter().find(|p| p.id == piece).map(|p| p.kind) {
                        Some(ZombieKind::Shuffler) => r.by[0] += 1,
                        Some(ZombieKind::Sprinter) => r.by[1] += 1,
                        Some(ZombieKind::Rammer) => r.by[2] += 1,
                        _ => {}
                    }
                    let me = &w.players[player as usize];
                    let touched = w.pieces.iter().find(|p| p.id == piece).is_some_and(|p| {
                        let Mind::Strike { attack, .. } = p.mind else { return false };
                        let d = me.pos - p.pos;
                        let wide = ram_of(p, w.ground()).map_or(radius_of(p.shape) + SAMURAI_RADIUS, |r| r.half_width);
                        let way = if attack == AttackKind::LegCharge || attack == AttackKind::Hop { p.yaw } else { p.aim };
                        if is_charge(attack) || attack == AttackKind::Headbutt && p.shape == Shape::Whole {
                            d.length() <= wide + 1e-3 && d.dot(geom::dir(way)) >= -HIT_PAD - 1e-3
                        } else {
                            let shape = attack_shape(attack, p.kind).1;
                            mind::footprint_hits(shape, glam::vec2(p.timer, p.timer2), p.aim, me.pos, f32::MAX)
                        }
                    });
                    r.untouched += !touched as usize;
                }
                _ => {}
            }
        }
        out_at.extend(s.homeward().map(|h| (h.0, tick)));
        // Standstills.
        if any {
            (changed, first_blow) = (tick, None);
        }
        if let Some(first) = first_blow.filter(|_| s.events().iter().any(|e| matches!(e, Event::Bat { .. }))) {
            r.in_vain = r.in_vain.max((tick - first.max(changed).max(roomless)) as f32 * DT);
        }
        // Somebody whole gets to each samurai who stands amid a heap.
        let hewn =
            s.events().iter().any(|e| matches!(e, Event::Cut { kept, .. } if before.get(kept).is_some_and(|p| p.shape == Shape::Whole)));
        let anybody = up > 0;
        for (k, me) in w.players.iter().enumerate() {
            if !me.connected || matches!(me.stance, Stance::Down { .. }) {
                heap[k] = None;
                continue;
            }
            let near = |far: f32, whole: bool| {
                let of = w.pieces.iter().filter(|p| (p.shape == Shape::Whole) == whole && !matches!(p.mind, Mind::Arrive { .. }));
                of.filter(|p| p.pos.distance(me.pos) <= far).count()
            };
            if let Some((since, from)) = heap[k] {
                if near(1.5, true) > 0 || hewn {
                    r.heaps.push((tick - since) as f32 * DT);
                    heap[k] = None;
                } else if near(5.0, false) < 20 && me.pos.distance(from) > 5.0 || !anybody {
                    heap[k] = None;
                }
            } else if anybody && near(5.0, false) >= 20 && near(1.5, true) == 0 {
                heap[k] = Some((tick, me.pos));
            }
        }
        before = w.pieces.iter().map(|p| (p.id, p.clone())).collect();
    }
    let w = s.world();
    r.heaps.extend(heap.into_iter().flatten().map(|h| (w.tick - h.0) as f32 * DT).filter(|t| *t > 10.0));
    r.hits = touches.hits;
    r.blows = touches.blows;
    r.secs = w.tick as f32 * DT;
    r.ended = match w.over {
        Some(End::Bell) => "bell",
        Some(_) => "fell",
        None => "time",
    };
    digest = format!("{w:?}").bytes().fold(digest, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    (r, digest)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |n: usize| args.get(n).map(String::as_str);
    let scenario = if arg(0) == Some("endless") { Scenario::Run } else { Scenario::Night };
    let place = if arg(1) == Some("bath") { Place::Bath } else { Place::Fair };
    let number = |n: usize, or: u64| arg(n).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (players, runs, first) = (number(2, 1) as u8, number(3, 100), number(4, 0));
    let hands = std::env::var("SEV_HANDS").ok().and_then(|n| n.parse().ok()).unwrap_or(2u64).max(1);
    let one = |seed: u64| {
        let played = std::panic::catch_unwind(|| {
            let (mut r, digest) = play(place, scenario, players, seed);
            // A few of them twice.
            if seed < first + 5 && play(place, scenario, players, seed).1 != digest {
                (r.wrong, r.first_wrong) = (r.wrong + 1, "not the same twice".into());
            }
            r
        });
        played.unwrap_or_else(|_| Run { seed, wrong: 1, ended: "panic", first_wrong: "panic".into(), ..Run::default() })
    };
    let one = &one;
    let mut all: Vec<Run> = std::thread::scope(|scope| {
        let hand = |k: u64| move || (first..first + runs).filter(|s| s % hands == k).map(one).collect::<Vec<_>>();
        let hands: Vec<_> = (0..hands).map(|k| scope.spawn(hand(k))).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    all.sort_by_key(|r| r.seed);
    println!("{HEAD}");
    let mode = if scenario == Scenario::Night { "night" } else { "endless" };
    for r in &all {
        let hits = |f: &dyn Fn(&Hit) -> bool| r.hits.iter().filter(|h| f(h)).count();
        let unwarned = |who: Pushed| hits(&|h| h.touched && !h.warned && h.pushed == who);
        let late = |t: f32| r.heaps.iter().filter(|&&h| h > t).count();
        println!(
            "{place:?},{mode},{players},{},{:.1},{},{},{},{:.1},{},{},{},{},{},{},{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.1},{:.4},{},{},{},{},{},{},{:.1},{},{},{},{:.2},{},{},{},{:.3},{},{},{:.3},{},{},{},{},{},{},{},{},{},{},{},{}",
            r.seed, r.secs, r.ended, r.pieces, r.over_160.0, r.over_160.1 as f32 * DT, r.over_180, r.crumbled[0], r.crumbled[1], r.too_soon, r.left_out,
            r.strokes[0], r.strokes[1], r.rows[0], r.rows[1], r.longest_row, r.waits.new, r.waits.new_held, r.waits.bare, r.waits.bare_held, r.in_vain, r.off_line, r.hurt, r.untouched, r.wrong,
            r.heaps.len(), late(10.0), late(20.0), r.heaps.iter().fold(0.0f32, |a, b| a.max(*b)), r.up, r.heads, r.small, r.quiet, r.touching[0], r.touching[1], r.touching[2], r.deepest, r.behind[0], r.behind[1], r.stride, r.by[0], r.by[1], r.by[2], r.rammers,
            hits(&|h| !h.touched), hits(&|h| !h.began), hits(&|h| h.is_after_a_roll()), hits(&|h| h.is_after_a_roll() && !h.touched),
            unwarned(Pushed::ByWhomItHurts), unwarned(Pushed::ByAPartner), unwarned(Pushed::ByNobody), r.first_wrong
        );
    }
    // In short.
    let sum = |f: fn(&Run) -> usize| all.iter().map(f).sum::<usize>();
    let most = |f: fn(&Run) -> f32| all.iter().map(f).fold(0.0f32, f32::max);
    let mut pieces: Vec<usize> = all.iter().map(|r| r.pieces).collect();
    pieces.sort_unstable();
    let at = |q: f32| pieces[((pieces.len() - 1) as f32 * q).round() as usize];
    let minutes = all.iter().map(|r| r.secs).sum::<f32>() / 60.0;
    let heaps: Vec<f32> = all.iter().flat_map(|r| r.heaps.clone()).collect();
    let soon = heaps.iter().filter(|h| **h <= 10.0).count() as f32 * 100.0 / heaps.len().max(1) as f32;
    eprintln!(
        "{mode} {place:?} {players} | {} runs, {minutes:.0} min, {} to the bell | wrong {} | untouched {} of {} | off line {:.3} m | rows of ten {} ({:.2} a run), of twenty {} ({:.2}), longest {} | nobody new {:.2} s, held {:.2} s, nobody up {:.2} s, held {:.2} s, in the first act {:.2} s | in vain {:.1} s, over 10 s in {} runs | crumbled {} ({:.2} a minute), at the ceiling {}, too soon {} | pieces {} {} {}, over 160 in {} runs, over 180 in {} | cuts left out {} | heaps {}, within 10 s {soon:.1} %, over 20 s {}, slowest {:.1} s | touching {} ticks, over 5 cm {}, over 10 cm {}, deepest {:.3} m | hurt from behind {}, while pushing {} | longest stride {:.3} m | hurt by Shufflers {}, Sprinters {}, Rammers {}, of whom {} came",
        all.len(), all.iter().filter(|r| r.ended == "bell").count(), sum(|r| r.wrong), sum(|r| r.untouched), sum(|r| r.hurt), most(|r| r.off_line),
        sum(|r| r.rows[0]), sum(|r| r.rows[0]) as f32 / all.len() as f32, sum(|r| r.rows[1]), sum(|r| r.rows[1]) as f32 / all.len() as f32,
        all.iter().map(|r| r.longest_row).max().unwrap_or(0), most(|r| r.waits.new), most(|r| r.waits.new_held),
        most(|r| r.waits.bare), most(|r| r.waits.bare_held), most(|r| r.quiet), most(|r| r.in_vain), all.iter().filter(|r| r.in_vain > 10.0).count(),
        sum(|r| r.crumbled[0] + r.crumbled[1]), sum(|r| r.crumbled[0] + r.crumbled[1]) as f32 / minutes, sum(|r| r.crumbled[1]), sum(|r| r.too_soon),
        at(0.5), at(0.9), at(1.0), all.iter().filter(|r| r.over_160.0 > 0).count(), all.iter().filter(|r| r.over_180 > 0).count(), sum(|r| r.left_out),
        heaps.len(), heaps.iter().filter(|h| **h > 20.0).count(), heaps.iter().fold(0.0f32, |a, b| a.max(*b)),
        sum(|r| r.touching[0]), sum(|r| r.touching[1]), sum(|r| r.touching[2]), most(|r| r.deepest), sum(|r| r.behind[0]), sum(|r| r.behind[1]), most(|r| r.stride),
        sum(|r| r.by[0]), sum(|r| r.by[1]), sum(|r| r.by[2]), sum(|r| r.rammers),
    );
    let hits: Vec<Hit> = all.iter().flat_map(|r| r.hits.clone()).collect();
    eprintln!("{mode} {place:?} {players} | {}", touch::told(&hits));
    eprintln!("{mode} {place:?} {players} | {}", touch::after_a_push(&hits));
    let blows: Vec<touch::Blow> = all.iter().flat_map(|r| r.blows.clone()).collect();
    eprintln!("{mode} {place:?} {players} | {}", touch::moved_blows(&blows, all.len()));
}
