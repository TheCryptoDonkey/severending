mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::arena::StallSpot;
use sev_sim::cut::radius_of;
use sev_sim::nav::{Field, Grid};
use sev_sim::rng::Rng;
use sev_sim::tune::*;
use sev_sim::*;

const BIG: [(Shape, Parts); 3] =
    [(Shape::Whole, Parts::ALL), (Shape::Upper, Parts(Parts::ALL.0 & !Parts::LEGS.0)), (Shape::Legs, Parts::LEGS)];
const SMALL: [(Shape, Parts); 5] = [
    (Shape::Arm, Parts(1 << 2 | 1 << 4 | 1 << 6)),
    (Shape::Sleeve, Parts::ARM_L),
    (Shape::Hand, Parts(1 << 4 | 1 << 6)),
    (Shape::Palm, Parts::PALM_L),
    (Shape::Fingers, Parts::FINGERS_L),
];

fn spots() -> &'static [StallSpot] {
    &Arena::fair().stalls
}

/// Across the stall, and the two middles of its long sides moved out by `pad`.
fn sides(s: &StallSpot, pad: f32) -> [Vec2; 2] {
    let mid = (s.min + s.max) * 0.5;
    if s.max.x - s.min.x < s.max.y - s.min.y {
        [vec2(s.min.x - pad, mid.y), vec2(s.max.x + pad, mid.y)]
    } else {
        [vec2(mid.x, s.min.y - pad), vec2(mid.x, s.max.y + pad)]
    }
}

fn depth(s: &StallSpot, p: Vec2, r: f32) -> f32 {
    r - p.distance(p.clamp(s.min, s.max))
}

/// An empty fair with one still samurai and nobody near.
fn alone(at: Vec2) -> Sim {
    let mut s = sim(1, Scenario::Quiet, 5);
    s.world_mut().players[0].pos = at;
    s.world_mut().pieces[0].pos = vec2(0.0, 14.0);
    freeze(&mut s, 0);
    s
}

fn shape_as(s: &mut Sim, i: usize, (shape, parts): (Shape, Parts), at: Vec2) {
    let p = &mut s.world_mut().pieces[i];
    (p.shape, p.parts, p.pos, p.mind, p.vel) = (shape, parts, at, Mind::Roam, Vec2::ZERO);
}

/// A free place to stand near a post, looking at it.
fn beside(s: &StallSpot) -> Vec2 {
    let arena = Arena::fair();
    (0..64)
        .map(|k| s.post + sev_sim::geom::dir(k as f32 * 0.1) * 1.8)
        .find(|&p| sev_sim::geom::is_free(arena, p, 0.5) && depth(s, p, 0.5) < 0.0)
        .unwrap()
}

#[test]
fn every_stall_is_cut_falls_lies_there_and_gets_up_again() {
    for (i, spot) in spots().iter().enumerate() {
        for action in [Action::Slash(Swing::Left), Action::Slash(Swing::DownRight), Action::Spin { clockwise: true }] {
            let mut s = alone(beside(spot));
            s.world_mut().players[0].yaw = sev_sim::geom::yaw_of(spot.post - beside(spot));
            let mut log = Vec::new();
            for tick in 0..1600u32 {
                // Swing all the time: only a stall that has rested can be cut.
                let num = tick / 70 + 1;
                s.step(&[act(action, num)]);
                assert!(!s.events().iter().any(|e| matches!(e, Event::Whiff { .. })) || tick > 70, "a cut stall is not a miss");
                for e in s.events() {
                    match *e {
                        Event::StallCut { player: 0, stall } => log.push((stall, 'c', tick)),
                        Event::StallDown { stall } => log.push((stall, 'd', tick)),
                        Event::StallUp { stall } => log.push((stall, 'u', tick)),
                        _ => {}
                    }
                }
                let down = log.iter().rev().find(|l| l.0 == i as u8 && l.1 != 'c').is_some_and(|l| l.1 == 'd');
                assert_eq!(s.world().fallen_stalls() >> i & 1 == 1, down);
            }
            let mine: Vec<_> = log.iter().filter(|l| l.0 == i as u8).copied().collect();
            let order: String = mine.iter().map(|l| l.1).collect();
            assert!(order.starts_with("cduc"), "{} {action:?} {log:?}", spot.id);
            let secs = |a: usize, b: usize| (mine[b].2 - mine[a].2) as f32 * DT;
            assert!((secs(0, 1) - STALL_FALL).abs() < 0.001 && (secs(1, 2) - STALL_DOWN).abs() < 0.001, "{mine:?}");
            // Up, rested, and then the next swing that comes round.
            let wait = secs(2, 3) - STALL_RISE - STALL_REST;
            assert!((0.0..1.3).contains(&wait), "{wait}");
        }
    }
}

#[test]
fn the_same_swing_cuts_the_stall_and_the_zombie() {
    for spot in spots() {
        let at = beside(spot);
        let mut s = alone(at);
        let ahead = (spot.post - at).normalize();
        s.world_mut().players[0].yaw = sev_sim::geom::yaw_of(ahead);
        let near = at + sev_sim::geom::dir(sev_sim::geom::yaw_of(ahead) + 0.7);
        s.world_mut().pieces[0].pos = near;
        let events = slash(&mut s, Action::Slash(Swing::Left));
        assert!(events.iter().any(|e| matches!(e, Event::StallCut { .. })), "{}", spot.id);
        assert!(events.iter().any(|e| matches!(e, Event::Cut { .. })), "{}", spot.id);
    }
    // Out of reach, or behind, nothing is cut.
    let mut s = alone(spots()[1].post - vec2(4.0, 0.0));
    s.world_mut().players[0].yaw = 1.57;
    assert!(!slash(&mut s, Action::Slash(Swing::Left)).iter().any(|e| matches!(e, Event::StallCut { .. })));
    let mut s = alone(spots()[1].post - vec2(2.0, 0.0));
    s.world_mut().players[0].yaw = -1.57;
    assert!(!slash(&mut s, Action::Slash(Swing::Left)).iter().any(|e| matches!(e, Event::StallCut { .. })));
}

/// Holds these stalls down for good.
fn hold(s: &mut Sim, mask: u8) {
    for i in 0..spots().len() {
        if mask >> i & 1 == 1 {
            s.world_mut().stalls[i] = Stall::Down { left: STALL_DOWN };
        }
    }
}

#[test]
fn big_pieces_go_round_and_small_ones_go_under() {
    for (i, spot) in spots().iter().enumerate() {
        for (from, to) in [(0, 1), (1, 0)] {
            let ends = sides(spot, 1.4);
            for kind in BIG.into_iter().chain(SMALL) {
                let big = BIG.contains(&kind);
                let mut s = alone(ends[to]);
                shape_as(&mut s, 0, kind, ends[from]);
                let r = radius_of(kind.0);
                let mut nearest = f32::MAX;
                let mut roundabout: f32 = 0.0;
                // Long enough for legs to walk right round the shops.
                for tick in 0..if big { 4200 } else { 900 } {
                    hold(&mut s, 1 << i);
                    s.world_mut().players[0].balance = 3;
                    s.world_mut().players[0].pos = ends[to];
                    s.step(&[]);
                    let p = &s.world().pieces[0];
                    if big {
                        assert!(depth(spot, p.pos, r) < 0.02, "{} {:?} inside at {} tick {tick}", spot.id, p.shape, p.pos);
                    }
                    nearest = nearest.min(p.pos.distance(ends[to]));
                    roundabout = roundabout.max(p.pos.distance(ends[from]));
                    if nearest < 1.6 {
                        break;
                    }
                }
                // An upper body only drags itself: enough that it has set off.
                let there = nearest < 1.6 || kind.0 == Shape::Upper && roundabout > 6.0;
                assert!(there, "{} {:?} from side {from}: nearest {nearest}, got {roundabout} away", spot.id, kind.0);
                assert!(!big || roundabout > 3.0, "{} {:?} went straight through", spot.id, kind.0);
            }
        }
    }
}

#[test]
fn a_samurai_is_stopped_and_jumps_it() {
    for (i, spot) in spots().iter().enumerate() {
        for (from, to) in [(0, 1), (1, 0)] {
            let ends = sides(spot, 2.0);
            let mv = (ends[to] - ends[from]).normalize();
            for jump in [false, true] {
                let mut s = alone(ends[from]);
                let mut snags = 0;
                for tick in 0..60 {
                    hold(&mut s, 1 << i);
                    // Take off just short of it.
                    let action = (jump && tick == 12).then_some(Action::Jump);
                    s.step(&[PlayerInput { mv, action, action_num: 1 }]);
                    snags += s.events().iter().filter(|e| matches!(e, Event::Snag { .. })).count();
                    if s.world().players[0].y <= BARRIER_CLEAR_Y {
                        assert!(depth(spot, s.world().players[0].pos, SAMURAI_RADIUS) < 0.01);
                    }
                }
                let over = (s.world().players[0].pos - (spot.min + spot.max) * 0.5).dot(mv);
                assert_eq!(over > 0.0, jump, "{} from side {from}, jump {jump}: {over}", spot.id);
                assert_eq!(snags, 0, "a snag names a barrier, and this is none");
                assert_eq!(s.world().players[0].balance, 3);
            }
        }
    }
}

/// Every spot under every stall, for every shape and for a samurai standing, running, crawling and away.
#[test]
fn whoever_it_lands_on_slides_clear_unhurt() {
    let arena = Arena::fair();
    let mut s = alone(Vec2::ZERO);
    let fresh = s.world().clone();
    for (i, spot) in spots().iter().enumerate() {
        let (nx, ny) = (((spot.max.x - spot.min.x) / 0.2) as i32, ((spot.max.y - spot.min.y) / 0.2) as i32);
        for (gx, gy) in (-2..=nx + 2).flat_map(|x| (-2..=ny + 2).map(move |y| (x, y))) {
            let at = spot.min + vec2(gx as f32, gy as f32) * 0.2;
            for who in 0..4 + BIG.len() + SMALL.len() {
                let r = if who < 4 { SAMURAI_RADIUS } else { radius_of(BIG.iter().chain(&SMALL).nth(who - 4).unwrap().0) };
                if !sev_sim::geom::is_free(arena, at, r) || depth(spot, at, r) < 0.02 {
                    continue;
                }
                s.world_mut().clone_from(&fresh);
                s.world_mut().players[0].pos = if who < 4 { at } else { vec2(0.0, 3.0) };
                let mut input = PlayerInput::default();
                match who {
                    0 => {}
                    1 => input.mv = vec2(0.6, 0.8),
                    2 => {
                        s.world_mut().players[0].stance = Stance::Down { t: 0.0 };
                        s.world_mut().players[0].balance = 0;
                    }
                    3 => s.world_mut().players[0].connected = false,
                    _ => shape_as(&mut s, 0, *BIG.iter().chain(&SMALL).nth(who - 4).unwrap(), at),
                }
                let big = (4..4 + BIG.len()).contains(&who);
                s.world_mut().stalls[i] = Stall::Falling { t: STALL_FALL - DT };
                let mut last = at;
                for tick in 0..20 {
                    s.step(&[input]);
                    let w = s.world();
                    let p = if who < 4 { w.players[0].pos } else { w.pieces[0].pos };
                    assert!(p.distance(last) < 0.45, "{} jumped from {last} to {p}", spot.id);
                    last = p;
                    assert!(sev_sim::geom::is_free(arena, p, r - 0.02), "{} pushed {who} from {at} into a wall at {p}", spot.id);
                    if tick == 0 {
                        assert!(s.events().contains(&Event::StallDown { stall: i as u8 }));
                        if who >= 4 && depth(spot, at, r) > r {
                            assert!(matches!(w.pieces[0].mind, Mind::Tripped { .. } | Mind::Tumble { .. }), "{:?}", w.pieces[0].mind);
                        }
                    }
                    if tick >= 5 && (who < 4 || big) {
                        assert!(depth(spot, p, r) < 0.02, "{}: {who} from {at} is still under it at {p} after {tick}", spot.id);
                    }
                    assert_eq!(w.players[0].balance, if who == 2 { 0 } else { 3 });
                }
            }
        }
    }
}

/// Coming down from a jump on top of a stall, at every point of it, and then walking off.
#[test]
fn nobody_is_stuck_on_or_beside_a_fallen_stall() {
    let mut s = alone(Vec2::ZERO);
    let fresh = s.world().clone();
    for (i, spot) in spots().iter().enumerate() {
        for side in 0..2 {
            for lead in 0..14 {
                let ends = sides(spot, 0.4 + lead as f32 * 0.25);
                let mv = (ends[1 - side] - ends[side]).normalize();
                if !sev_sim::geom::is_free(Arena::fair(), ends[side], SAMURAI_RADIUS) {
                    continue;
                }
                let mut open = 0;
                for away in 0..8 {
                    let mut from = Vec2::ZERO;
                    s.world_mut().clone_from(&fresh);
                    s.world_mut().players[0].pos = ends[side];
                    for n in 0..60 {
                        hold(&mut s, 1 << i);
                        let action = (n == 0).then_some(Action::Jump);
                        let mv = if n < 42 { mv } else { sev_sim::geom::dir(away as f32 * 0.785) };
                        s.step(&[PlayerInput { mv, action, action_num: 1 }]);
                        if n == 50 {
                            from = s.world().players[0].pos;
                            assert!(depth(spot, from, SAMURAI_RADIUS) < 0.01, "{}", spot.id);
                        }
                    }
                    open += (s.world().players[0].pos.distance(from) > 0.8) as u32;
                }
                assert!(open >= 3, "{} from side {side}, {lead}: only {open} of 8 ways lead off", spot.id);
            }
        }
    }
}

#[test]
fn no_set_of_fallen_stalls_seals_anything_off() {
    let arena = Arena::fair();
    let open = Grid::new(arena);
    let mut points: Vec<Vec2> = arena.player_starts.iter().copied().chain(arena.spawns.iter().map(|s| s.pos)).collect();
    points.extend(spots().iter().flat_map(|s| sides(s, 0.75)));
    points.extend(arena.passages.iter().map(|p| (p.min + p.max) * 0.5));
    points.extend((0..400).map(|k| vec2((k % 20) as f32 * 2.4 - 22.8, (k / 20) as f32 * 1.7 - 16.1)).filter(|&p| open.walkable(p)));
    let mut wide = open.clone();
    let mut field = Field::default();
    for mask in 0..1u8 << spots().len() {
        wide.block_stalls(&open, Ground { fallen: mask, ..Ground::clear(arena) });
        for (i, s) in spots().iter().enumerate() {
            let [a, b] = sides(s, 0.6);
            assert_eq!(wide.line_clear(a, b), mask >> i & 1 == 0, "{} with {mask:04b}", s.id);
        }
        wide.flood(arena.player_starts[0], &mut field);
        for &p in &points {
            assert!(wide.reachable(&field, p), "{p} is cut off with {mask:04b}");
        }
    }
}

/// Stalls falling all the time among a crowd being cut up: nobody inside one for longer than it takes to slide off, nobody in a wall.
#[test]
fn a_busy_fair_with_stalls_coming_down_keeps_everyone_out_of_them() {
    for seed in 0..4u64 {
        let mut s = sim(2, if seed % 2 == 0 { Scenario::Stress } else { Scenario::Run }, seed);
        let mut rng = Rng::new(seed);
        let mut inputs = [PlayerInput::default(); 2];
        let mut inside = vec![0u32; 182];
        for tick in 0..3600u32 {
            inputs.iter_mut().for_each(|i| {
                random_input(&mut rng, i);
            });
            let w = s.world_mut();
            w.players.iter_mut().for_each(|p| p.balance = 3);
            if tick % 40 == 0 {
                let i = rng.below(spots().len());
                if matches!(w.stalls[i], Stall::Up { .. }) {
                    w.stalls[i] = Stall::Falling { t: 0.0 };
                    w.players[0].pos = sides(&spots()[i], -0.3)[tick as usize / 40 % 2];
                }
            }
            s.step(&inputs);
            check_world(&s);
            let w = s.world();
            let fallen = Ground { fallen: w.fallen_stalls(), ..Ground::clear(Arena::fair()) };
            let bodies = w.players.iter().map(|p| (p.pos, SAMURAI_RADIUS, p.y <= BARRIER_CLEAR_Y));
            let pieces = w.pieces.iter().map(|p| (p.pos, radius_of(p.shape), BIG.iter().any(|b| b.0 == p.shape)));
            for (n, (pos, r, solid)) in bodies.chain(pieces).enumerate() {
                let under = solid && fallen.fallen_stalls().any(|f| depth(f, pos, r) > 0.05);
                inside[n] = if under { inside[n] + 1 } else { 0 };
                assert!(inside[n] <= 6, "body {n} has been inside a stall for {} ticks at {pos}", inside[n]);
            }
        }
    }
}

#[test]
fn cutting_stalls_is_repeatable() {
    let play = |seed: u64| {
        let mut s = sim(2, Scenario::Night, seed);
        let mut rng = Rng::new(3);
        let mut inputs = [PlayerInput::default(); 2];
        let (mut shots, mut cuts) = (Vec::new(), 0);
        for tick in 0..5400u32 {
            for (k, i) in inputs.iter_mut().enumerate() {
                random_input(&mut rng, i);
                if tick % 200 < 60 {
                    let post = spots()[(tick as usize / 200 + k) % 4].post;
                    i.mv = (post - s.world().players[k].pos).normalize_or_zero();
                }
            }
            s.world_mut().players.iter_mut().for_each(|p| p.balance = 3);
            s.step(&inputs);
            cuts += s.events().iter().filter(|e| matches!(e, Event::StallCut { .. })).count();
            if tick % 60 == 59 {
                shots.push(serde_json::to_string(s.world()).unwrap());
            }
        }
        assert!(cuts > 3, "only {cuts} stalls cut");
        shots
    };
    assert!(play(21) == play(21));
    assert!(play(21) != play(22));
}

/// Whoever is partly under a stall that has come down is moved out of it by the shortest way, and flies from there: struck from that side, however hard, in one
/// piece or two, nothing big ever comes out on the other. Nor does it get further in a tick than the hardest blow and being eased out make together.
#[test]
fn nobody_is_knocked_through_a_stall() {
    let most = KNOCK_AWAY * STRONG_BAT * THROW_DECAY * (-THROW_DECAY * DT).exp() * DT + geom::EASE + 1e-3;
    let torso = (Shape::Upper, Parts::HEAD_TORSO);
    let leg = (Shape::Leg, Parts::LEG_L);
    let swings = [Swing::Left, Swing::Right, Swing::UpLeft, Swing::UpRight, Swing::DownLeft, Swing::DownRight].map(Action::Slash);
    let actions = swings.into_iter().chain([true, false].map(|clockwise| Action::Spin { clockwise }));
    let big = |p: &Piece| matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs | Shape::Leg);
    let mut furthest = 0.0f32;
    for (i, spot) in spots().iter().enumerate() {
        let mid = (spot.min + spot.max) * 0.5;
        for (side, action) in actions.clone().flat_map(|a| [(0, a), (1, a)]) {
            let out = (sides(spot, 1.0)[side] - mid).normalize();
            for ((shape, parts), deep) in BIG.into_iter().chain([torso, leg]).flat_map(|b| [0.05, 0.2, 0.35, 0.5, 0.65].map(|d| (b, d))) {
                let who = format!("{} from side {side}, {action:?} at {parts:?}, {deep} m deep", spot.id);
                let at = sides(spot, radius_of(shape) - deep)[side];
                let me = sides(spot, 1.6)[side];
                let mut s = alone(me);
                s.world_mut().players[0].yaw = geom::yaw_of(-out);
                let mut struck = false;
                for tick in 0..80 {
                    hold(&mut s, 1 << i);
                    if !struck {
                        shape_as(&mut s, 0, (shape, parts), at);
                    }
                    let old: Vec<(PieceId, Vec2)> = s.world().pieces.iter().map(|p| (p.id, p.pos)).collect();
                    s.world_mut().players[0].shield = 1.0;
                    s.step(&[PlayerInput { mv: Vec2::ZERO, action: (tick == 0).then_some(action), action_num: 1 }]);
                    struck |= s.events().iter().any(|e| matches!(e, Event::Cut { .. } | Event::Bat { .. }));
                    for p in s.world().pieces.iter().filter(|p| big(p)) {
                        assert!((p.pos - mid).dot(out) > 0.0, "{who}: on the far side at {} after {tick} ticks", p.pos);
                        if let Some(o) = old.iter().find(|o| o.0 == p.id && struck) {
                            furthest = furthest.max(o.1.distance(p.pos));
                            assert!(o.1.distance(p.pos) <= most, "{who}: {} m in a tick", o.1.distance(p.pos));
                        }
                    }
                }
                assert!(struck, "{who}: not struck");
            }
        }
    }
    println!("{furthest:.3} m in a tick at most, {most:.3} allowed");
}
