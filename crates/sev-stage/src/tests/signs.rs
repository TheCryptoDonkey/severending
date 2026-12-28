//! Lines and circles as announced: from the points and ticks that are sent, and from nothing else.

use super::*;
use sev_sim::{Circle, Way};

const BENDS: [Vec2; 5] = [vec2(-3.0, 4.0), vec2(1.0, 5.0), vec2(3.0, 2.0), vec2(-1.0, 0.5), vec2(-3.5, 2.0)];

/// Whoever stands by the samurai and is at `mind`, and what is announced of them.
fn announced(kind: ZombieKind, parts: Parts, mind: Mind) -> View {
    let mut sim = quiet(1);
    become_(&mut sim, kind, parts, vec2(-3.0, 4.0));
    let w = sim.world_mut();
    w.players[0].pos = vec2(0.0, 7.0);
    let p = &mut w.pieces[0];
    // What the piece itself says leads somewhere else.
    (p.mind, p.aim, p.yaw, p.timer, p.timer2) = (mind, 2.6, 2.6, -3.0, 4.0);
    let mut view = view_of(w);
    view.config.scenario = Scenario::Tryout;
    view.world.tick = 1000;
    view
}

fn way(count: usize) -> Way {
    let mut points = [Vec2::ZERO; 5];
    points[..count].copy_from_slice(&BENDS[..count]);
    Way { piece: 0, points, count: count as u8, half: 0.62, from: 1040, ticks: 50 }
}

fn pointed(view: &mut View, count: usize) {
    let piece = view.world.pieces[0].id;
    view.world.ways = vec![Way { piece, ..way(count) }];
}

/// What lies on the floor of attacks: no shadows, rings or chevrons.
fn on_the_floor(stage: &Stage) -> Vec<Decal> {
    let attack = |d: &&Decal| match d.shape {
        DecalShape::Lane | DecalShape::Disc | DecalShape::Arc { .. } => true,
        DecalShape::Arrow => d.size.x > 0.4,
        _ => false,
    };
    stage.scene().decals.iter().filter(attack).copied().collect()
}

fn shot(view: &View, tick: u32) -> Vec<Decal> {
    let mut view = view_of(&view.world);
    view.config.scenario = Scenario::Tryout;
    view.world.tick = tick;
    let mut stage = Stage::new(library());
    frames(&mut stage, &view, 1, &StageOptions::default());
    on_the_floor(&stage)
}

/// Where along the points a place is, if it is on them.
fn along(points: &[Vec2], at: Vec2) -> Option<f32> {
    let mut before = 0.0;
    for w in points.windows(2) {
        let (d, long) = (w[1] - w[0], w[0].distance(w[1]));
        let on = (at - w[0]).dot(d) / long;
        if (-1e-3..=long + 1e-3).contains(&on) && at.distance(w[0] + d / long * on) < 2e-3 {
            return Some(before + on);
        }
        before += long;
    }
    None
}

#[test]
fn an_announced_line_is_the_points_that_were_sent_and_no_other() {
    let winds = Mind::WindUp { attack: AttackKind::LegCharge, t: 0.4, total: 0.9 };
    let runs = Mind::Strike { attack: AttackKind::LegCharge, t: 0.3, total: 0.6 };
    for count in 2..=5 {
        // Whatever its piece is seen to be at: on another phone the line is there first.
        for mind in [Mind::Roam, winds, runs] {
            let mut view = announced(ZombieKind::Sprinter, Parts::LEGS, mind);
            pointed(&mut view, count);
            let points = &BENDS[..count];
            let long: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            for (tick, gone) in [(1000, 0.0), (1039, 0.0), (1040, 0.0), (1050, 0.2), (1080, 0.8), (1085, 0.9)] {
                let what = format!("{count} points, {mind:?}, tick {tick}");
                let all = shot(&view, tick);
                let mut stretches: Vec<(f32, f32)> = Vec::new();
                for d in &all {
                    let (at, dir) = (vec2(d.pos.x, d.pos.z), vec2(d.yaw.sin(), d.yaw.cos()));
                    // Halves of a line that can only be avoided lie beside its middle.
                    let side = vec2(dir.y, -dir.x) * 0.31;
                    let middle = [at, at + side, at - side].into_iter().find(|m| along(points, *m).is_some());
                    let from = middle.and_then(|m| along(points, m)).unwrap_or_else(|| panic!("{what}: {d:?} is off the line"));
                    let ahead = if d.shape == DecalShape::Arrow { d.size.x } else { d.size.y };
                    stretches.push((from, from + ahead));
                }
                stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut at = gone * long;
                assert!(stretches[0].0 > at - 0.01, "{what}: behind the runner");
                // The first stretch is a full lane: it begins where the runner is, not somewhere before it.
                let is_lane = gone * long < points[0].distance(points[1]) - 0.02;
                assert!(!is_lane || stretches[0].0 < at + 0.02, "{what}: it begins at {:.2}, the runner is at {at:.2}", stretches[0].0);
                for (from, to) in &stretches {
                    assert!(from - at < 0.65, "{what}: a hole from {at:.2} to {from:.2}");
                    at = at.max(*to);
                }
                assert!((at - long).abs() < 0.02, "{what}: ends at {at:.2} of {long:.2}");
                let lanes: Vec<_> = all.iter().filter(|d| d.shape == DecalShape::Lane && d.size.x > 0.3).collect();
                let wide: f32 = lanes.iter().map(|d| d.size.x).sum();
                let first = points[0].distance(points[1]);
                assert!(gone * long > first - 0.02 || (wide - 0.62).abs() < 1e-4, "{what}: {wide} to either side");
            }
            assert!(shot(&view, 1090).is_empty(), "{count} points, {mind:?}: there after it was run");
        }
    }
}

#[test]
fn lines_and_circles_fill_by_their_own_ticks() {
    let mut view = announced(ZombieKind::Rammer, Parts::HEAD_TORSO, Mind::Roam);
    pointed(&mut view, 2);
    view.world.circles.push(Circle { piece: 77, at: vec2(1.0, 6.0), radius: 1.7, lands: 1070 });
    let filled = |tick: u32| {
        let all = shot(&view, tick);
        let of = |lane: bool| all.iter().filter(|d| (d.shape == DecalShape::Lane) == lane).map(|d| d.fill).fold(0.0, f32::max);
        (of(true), of(false))
    };
    // The same time left is the same filling, on either of them.
    assert_eq!(filled(1000).0, filled(1030).1);
    assert_eq!(filled(1010).0, filled(1040).1);
    let (half, whole) = (filled(1004), filled(1040));
    assert!((half.0 - 0.5).abs() < 1e-3 && whole.0 == 1.0, "{half:?} {whole:?}");
    // Gone in the tick in which it lands, there until then, whoever threw it is there or not.
    assert!(filled(1069).1 > 0.98 && filled(1070).1 == 0.0);
    // Where it is and how large, both halves of it: nobody knows yet what helps against it.
    let discs: Vec<Decal> = shot(&view, 1030).into_iter().filter(|d| d.shape != DecalShape::Lane).collect();
    assert_eq!(discs.len(), 2);
    assert!(discs.iter().all(|d| d.pos.distance(v3(1.0, 0.0, 6.0)) < 0.05 && d.size == Vec2::splat(1.7)), "{discs:?}");
    assert!(discs[0].dashed != discs[1].dashed && (math::wrap(discs[0].yaw - discs[1].yaw).abs() - PI).abs() < 1e-3);
    // The slam of a torso can be jumped: one amber disc, instead of the one it would have had.
    view.world.circles[0].piece = view.world.pieces[0].id;
    view.world.pieces[0].mind = Mind::WindUp { attack: AttackKind::Slam, t: 0.5, total: 1.2 };
    let discs: Vec<Decal> = shot(&view, 1030).into_iter().filter(|d| d.shape != DecalShape::Lane).collect();
    assert_eq!(discs.len(), 1, "{discs:?}");
    assert!(discs[0].shape == DecalShape::Disc && !discs[0].dashed && discs[0].size == Vec2::splat(1.7), "{discs:?}");
}

#[test]
fn an_announced_line_sparks_at_its_bends_and_is_seen_from_far_along_it() {
    let mut view = announced(ZombieKind::Sprinter, Parts::LEGS, Mind::Strike { attack: AttackKind::LegCharge, t: 0.0, total: 0.6 });
    pointed(&mut view, 5);
    let mut stage = Stage::new(library());
    let mut knocks = 0;
    for tick in 1030..1095 {
        view.world.tick = tick;
        frames(&mut stage, &view, 1, &StageOptions::default());
        knocks += usize::from(heard(&stage, Sfx::Kick));
    }
    assert_eq!(knocks, 3);
    // Its start is out of sight, its end at the samurai's feet.
    let far = |view: &View| shot(view, 1020).iter().map(|d| d.color[3]).fold(0.0, f32::max);
    let close = far(&view);
    view.world.ways[0].points[0] = vec2(40.0, 40.0);
    view.world.pieces[0].pos = vec2(40.0, 40.0);
    assert_eq!(far(&view), close);
}
