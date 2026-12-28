//! What only the Try-out has: legs by themselves.

use super::*;

const LEGS: [Parts; 2] = [Parts::LEG_L, Parts::LEG_R];
const KINDS: [ZombieKind; 8] = [
    ZombieKind::Shuffler,
    ZombieKind::Sprinter,
    ZombieKind::Boxer,
    ZombieKind::Hugger,
    ZombieKind::Drummer,
    ZombieKind::Stitcher,
    ZombieKind::Rammer,
    ZombieKind::Lobber,
];

pub fn model(kind: ZombieKind) -> &'static sev_render::Model {
    let lib = library();
    match kind {
        ZombieKind::Shuffler => &lib.shuffler,
        ZombieKind::Sprinter => &lib.sprinter,
        ZombieKind::Boxer => &lib.boxer,
        ZombieKind::Hugger => &lib.hugger,
        ZombieKind::Stitcher => &lib.stitcher,
        ZombieKind::Rammer => &lib.rammer,
        ZombieKind::Lobber => &lib.lobber,
        ZombieKind::Drummer => &lib.drummer,
    }
}

/// One piece of a zombie, alone, some way off the samurai.
fn alone(kind: ZombieKind, parts: Parts, mind: Mind) -> View {
    let mut sim = quiet(1);
    become_(&mut sim, kind, parts, vec2(0.0, -3.0));
    let w = sim.world_mut();
    w.players[0].pos = vec2(0.0, 9.0);
    w.pieces[0].mind = mind;
    view_of(w)
}

#[test]
fn a_hip_is_open_only_on_a_leg_by_itself() {
    for kind in KINDS {
        let names = &model(kind).nodes;
        let mesh =
            |name: &str| names.iter().find(|n| n.name == name).and_then(|n| n.mesh).unwrap_or_else(|| panic!("{kind:?} has no {name}")).0;
        let hips = [mesh("cap_hip_l"), mesh("cap_hip_r")];
        let seam = mesh("seam_waist");
        for bits in reachable(kind) {
            let mut stage = Stage::new(library());
            let scene = stage.frame(&alone(kind, Parts(bits), Mind::Roam), &[], DT, &StageOptions::default());
            let drawn = |m: u32| scene.instances.iter().any(|i| i.mesh.0 == m);
            assert_eq!(hips.map(drawn), LEGS.map(|l| l.0 == bits), "{kind:?} {bits:#b}");
            assert!(!drawn(seam), "{kind:?} {bits:#b}: no thread yet");
        }
    }
}

#[test]
fn a_pair_comes_in_two_and_goes_together_without_a_jump() {
    for kind in [ZombieKind::Shuffler, ZombieKind::Sprinter] {
        let pair = alone(kind, Parts::LEGS, Mind::Roam);
        let mut two = pair.clone();
        let mut right = two.world.pieces[0].clone();
        (two.world.pieces[0].parts, two.world.pieces[0].shape) = (Parts::LEG_L, Shape::Leg);
        two.world.pieces[0].mind = Mind::Tumble { t: 0.0, total: 0.5 };
        (right.id, right.parts, right.shape, right.mind) = (1000, Parts::LEG_R, Shape::Leg, two.world.pieces[0].mind);
        two.world.pieces.push(right);

        let mut stage = Stage::new(library());
        frames(&mut stage, &pair, 30, &StageOptions::default());
        let before = joints(&stage, &pair.world);
        frames(&mut stage, &two, 1, &StageOptions::default());
        let after = joints(&stage, &two.world);
        assert_eq!(after.len(), 6, "two legs of three joints");
        for (key, (at, _)) in &after {
            assert!(at.distance(before[key].0) < 0.05, "{kind:?} joint {} jumps {} m", key.1, at.distance(before[key].0));
        }

        for (p, x) in two.world.pieces.iter_mut().zip([-0.4, 0.4]) {
            p.pos.x += x;
            p.mind = Mind::Tripped { t: 0.6, total: 9.0 };
        }
        frames(&mut stage, &two, 60, &StageOptions::default());
        let lay = joints(&stage, &two.world);
        let mut made = pair.clone();
        made.world.pieces[0].mind = Mind::Tripped { t: 0.3, total: 1.2 };
        frames(&mut stage, &made, 1, &StageOptions::default());
        let met = joints(&stage, &made.world);
        for (key, (at, _)) in &lay {
            assert!(met[key].0.distance(*at) < 0.15, "{kind:?} joint {} jumps {} m", key.1, met[key].0.distance(*at));
        }
    }
}

#[test]
fn a_strangers_arm_is_put_on_without_a_jump() {
    let mut apart = alone(ZombieKind::Shuffler, Parts::HEAD_TORSO, Mind::Recover { t: 0.0, total: 9.0 });
    apart.config.scenario = Scenario::Tryout;
    let mut arm = apart.world.pieces[0].clone();
    arm.id += 1000;
    arm.origin = arm.id;
    arm.pos.x += 1.2;
    (arm.kind, arm.parts, arm.shape) = (ZombieKind::Sprinter, Parts::ARM_L, cut::shape_of(Parts::ARM_L));
    arm.legs = arm.kind;
    apart.world.pieces.push(arm);
    let mut stage = Stage::new(library());
    frames(&mut stage, &apart, 60, &StageOptions::default());
    let upper = rig::J::UpperL as usize;
    let lay = stage.actors[1].at[upper];
    let mut made = apart.clone();
    made.world.pieces.truncate(1);
    made.world.pieces[0].parts = Parts::HEAD_TORSO.with(Parts::ARM_L);
    frames(&mut stage, &made, 1, &StageOptions::default());
    let now = stage.actors[0].at[upper];
    assert!(now.distance(lay) < 0.15, "it jumps {} m", now.distance(lay));
}

/// How high the hip is, and how far the leg reaches along the floor, once a pose has settled.
fn settled(kind: ZombieKind, parts: Parts, mind: Mind) -> (f32, f32) {
    let view = alone(kind, parts, mind);
    let mut stage = Stage::new(library());
    frames(&mut stage, &view, 1, &StageOptions::default());
    check(stage.scene(), &format!("{kind:?} {mind:?}"));
    let a = &stage.actors[0];
    let j = if parts == Parts::LEG_L { [rig::J::ThighL, rig::J::FootL] } else { [rig::J::ThighR, rig::J::FootR] };
    let [hip, foot] = j.map(|j| a.at[j as usize]);
    (hip.y, vec2(hip.x - foot.x, hip.z - foot.z).length())
}

#[test]
fn a_leg_stands_crouches_flies_flat_and_lies() {
    let hop = AttackKind::Hop;
    for parts in LEGS {
        for kind in [ZombieKind::Shuffler, ZombieKind::Sprinter] {
            let (up, _) = settled(kind, parts, Mind::Roam);
            let (low, _) = settled(kind, parts, Mind::WindUp { attack: hop, t: 0.8, total: tune::HOP.wind });
            let (air, long) = settled(kind, parts, Mind::Strike { attack: hop, t: 0.28, total: tune::HOP.active });
            let (lies, flat) = settled(kind, parts, Mind::Recover { t: 1.0, total: tune::HOP.recover });
            let (fell, fallen) = settled(kind, parts, Mind::Tripped { t: 0.8, total: 1.2 });
            println!("{kind:?}: stands {up:.2}, crouches {low:.2}, flies at {air:.2} {long:.2} long, lies {lies:.2} {flat:.2} long");
            assert!(up > 0.5, "stands {up}");
            assert!(low < up * 0.65, "crouches to {low} of {up}");
            assert!(long > 0.4 && air < up, "flies {long} long at {air}");
            assert!(lies < 0.25 && flat > 0.35, "lies at {lies}, {flat} long");
            assert!(fell < 0.25 && fallen > 0.35, "lies at {fell}, {fallen} long");
        }
    }
}

/// Somebody on a crooked way that bounces at least so many times: winding up at first.
fn crooked(attack: AttackKind, bounces: usize) -> (View, ChargePath) {
    let (parts, run) = if attack == AttackKind::Hop { (Parts::LEG_R, tune::HOP) } else { (Parts::LEGS, tune::CROOKED_CHARGE) };
    let mut view = alone(ZombieKind::Sprinter, parts, Mind::WindUp { attack, t: 0.4, total: run.wind });
    view.world.players[0].pos = vec2(0.0, 0.0);
    let ground = view.world.ground();
    for n in 0..20_000u32 {
        let at = vec2(math::hash(n) - 0.5, math::hash(n ^ 0x5a5a) - 0.5) * 24.0;
        let aim = math::hash(n ^ 0x1111) * TAU;
        let path = charge_path(ground, at, aim, run.travel, cut::radius_of(cut::shape_of(parts)));
        let stretches = path.points().windows(2).map(|w| w[0].distance(w[1]));
        // Not in one corner: ways like those of the game.
        if path.points().len() == bounces + 2 && stretches.fold(f32::MAX, f32::min) > 0.9 {
            let p = &mut view.world.pieces[0];
            (p.pos, p.timer, p.timer2, p.aim, p.yaw) = (at, at.x, at.y, aim, aim);
            return (view, path);
        }
    }
    panic!("no way with {bounces} bounces");
}

/// As far along its way as `u` of its time, to the nearest whole tick: the rules know no others. How far that is.
fn run_to(view: &mut View, path: &ChargePath, u: f32) -> f32 {
    let p = &mut view.world.pieces[0];
    let (Mind::WindUp { attack, .. } | Mind::Strike { attack, .. }) = p.mind else { panic!("{:?}", p.mind) };
    let run = if attack == AttackKind::Hop { tune::HOP } else { tune::CROOKED_CHARGE };
    let ticks = (run.active / DT).round();
    let u = (ticks * u).round() / ticks;
    p.mind = Mind::Strike { attack, t: run.active * u, total: run.active };
    (p.pos, p.yaw) = path.at(run.travel * u);
    u
}

/// Every stretch painted on the floor: where along the way it begins and ends.
fn painted(scene: &Scene, path: &ChargePath) -> Vec<(f32, f32)> {
    let along = |q: Vec2, yaw: f32| {
        let mut before = 0.0;
        for w in path.points().windows(2) {
            let (d, long) = (w[1] - w[0], w[0].distance(w[1]));
            let on = (q - w[0]).dot(d) / long;
            let same_way = math::wrap(d.x.atan2(d.y) - yaw).abs() < 1e-3;
            if same_way && (-1e-3..=long + 1e-3).contains(&on) && q.distance(w[0] + d / long * on) < 1e-3 {
                return before + on;
            }
            before += long;
        }
        panic!("{q} is not on the way");
    };
    let mut all = Vec::new();
    for d in &scene.decals {
        let (at, way) = (vec2(d.pos.x, d.pos.z), vec2(d.yaw.sin(), d.yaw.cos()));
        let long = match d.shape {
            DecalShape::Lane => d.size.y,
            DecalShape::Arrow if d.pos.distance(flat(path.points()[path.points().len() - 1])) < 1.0 => d.size.x,
            _ => continue,
        };
        assert!(!d.dashed, "a dashed outline is for rolling under");
        all.push((along(at, d.yaw), along(at + way * long, d.yaw)));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

#[test]
fn the_line_drawn_is_the_way_that_is_run() {
    for (attack, bounces) in [
        (AttackKind::LegCharge, 0),
        (AttackKind::LegCharge, 1),
        (AttackKind::LegCharge, 2),
        (AttackKind::LegCharge, 3),
        (AttackKind::Hop, 0),
        (AttackKind::Hop, 1),
    ] {
        let (mut view, path) = crooked(attack, bounces);
        let mut stage = Stage::new(library());
        let first = path.points()[0].distance(path.points()[1]);
        frames(&mut stage, &view, 1, &StageOptions::default());
        for mut u in [0.0, 0.2, 0.45, 0.7, 0.9] {
            if u > 0.0 {
                u = run_to(&mut view, &path, u);
                frames(&mut stage, &view, 1, &StageOptions::default());
            }
            let gone = path.length() * u;
            let all = painted(stage.scene(), &path);
            let what = format!("{attack:?}, {bounces} bounces, at {u}: {all:?}");
            // One line, all of it still to come, without a hole wider than between two dashes, to the very end.
            let mut at = gone;
            for (from, to) in &all {
                assert!(*from > gone - 0.01, "behind the runner: {what}");
                assert!((*from - at) < 0.65, "a hole from {at} to {from}: {what}");
                at = at.max(*to);
            }
            assert!((path.length() - at).abs() < 0.02, "it ends at {at}: {what}");
            let lanes: Vec<_> = stage.scene().decals.iter().filter(|d| d.shape == DecalShape::Lane && d.size.x > 0.3).collect();
            assert_eq!(lanes.len(), usize::from(gone < first), "a full lane before the first bounce, none after: {what}");
            if let Some(lane) = lanes.first() {
                assert!((lane.size.y - (first - gone)).abs() < 0.01, "{what}");
            }
        }
    }
}

#[test]
fn a_line_that_cannot_hurt_any_more_is_gone() {
    let (mut view, path) = crooked(AttackKind::LegCharge, 1);
    let mut stage = Stage::new(library());
    frames(&mut stage, &view, 2, &StageOptions::default());
    run_to(&mut view, &path, 0.2);
    frames(&mut stage, &view, 1, &StageOptions::default());
    assert!(!painted(stage.scene(), &path).is_empty());
    let piece = view.world.pieces[0].id;
    stage.frame(&view, &[Event::Hurt { player: 0, piece, balance: 2 }], DT, &StageOptions::default());
    assert!(painted(stage.scene(), &path).is_empty(), "once on its way is all it does");
    // The next one counts again.
    view.world.pieces[0].mind = Mind::WindUp { attack: AttackKind::LegCharge, t: 0.4, total: tune::CROOKED_CHARGE.wind };
    frames(&mut stage, &view, 1, &StageOptions::default());
    assert!(!painted(stage.scene(), &path).is_empty());
}

#[test]
fn it_sparks_and_knocks_once_at_every_bounce() {
    for bounces in 0..4 {
        let (mut view, path) = crooked(AttackKind::LegCharge, bounces);
        let mut stage = Stage::new(library());
        // Everywhere is near enough to be heard.
        view.world.players[0].pos = path.points()[1];
        frames(&mut stage, &view, 30, &StageOptions::default());
        let ticks = (tune::CROOKED_CHARGE.active / DT) as u32;
        let mut knocks = 0;
        for n in 0..ticks {
            run_to(&mut view, &path, n as f32 / ticks as f32);
            // A frame while the clock stands still tells nothing new.
            for dt in [DT, 0.0] {
                stage.frame(&view, &[], dt, &StageOptions::default());
                knocks += usize::from(heard(&stage, Sfx::Kick));
            }
        }
        assert_eq!(knocks, bounces);
    }
}

#[test]
fn what_crumbles_is_small_dim_and_soon_over() {
    let mut view = alone(ZombieKind::Shuffler, Parts::ALL, Mind::Roam);
    view.world.players[0].pos = Vec2::ZERO;
    let crumbs = |n: u32| (0..n).map(|k| Event::Crumbled { piece: 100 + k, pos: vec2(k as f32 * 0.5, 2.0) }).collect::<Vec<_>>();
    // Petals drift through the fair all the time.
    let dust = |stage: &Stage| stage.scene().sprites.iter().filter(|s| s.shape == SpriteShape::Puff).count();
    for n in [1, 2, 5] {
        let mut stage = Stage::new(library());
        frames(&mut stage, &view, 5, &StageOptions::default());
        assert_eq!(dust(&stage), 0);
        stage.frame(&view, &crumbs(n), DT, &StageOptions::default());
        assert!(dust(&stage) > 0);
        assert!(stage.scene().sprites.iter().all(|s| s.shape != SpriteShape::Puff || s.color[3] < 0.35), "too bright");
        let mut heard_it = u32::from(heard(&stage, Sfx::Snag));
        for frame in 0..30 {
            stage.frame(&view, &[], DT, &StageOptions::default());
            heard_it += u32::from(heard(&stage, Sfx::Snag));
            assert!(stage.sounds().iter().all(|s| s.sfx != Sfx::Snag || s.gain < 0.4));
            assert!(frame < 26 || dust(&stage) == 0, "dust hangs about");
        }
        assert_eq!(heard_it, n.min(2), "{n} at once");
    }
}

#[test]
fn a_leg_is_heard_hopping_falling_and_getting_ready() {
    let mut view = alone(ZombieKind::Shuffler, Parts::LEG_L, Mind::Roam);
    view.world.players[0].pos = vec2(0.0, -1.0);
    let mut stage = Stage::new(library());
    let count = |view: &mut View, stage: &mut Stage, frames: u32, sfx: Sfx| {
        let mut n = 0;
        for _ in 0..frames {
            view.world.tick += 1;
            stage.frame(view, &[], DT, &StageOptions::default());
            n += u32::from(heard(stage, sfx));
        }
        n
    };
    let steps = count(&mut view, &mut stage, 210, Sfx::StepSoft);
    assert!((4..=6).contains(&steps), "a step at the end of each hop: {steps}");
    let mut falls = 0;
    for n in 0..60 {
        view.world.pieces[0].mind = Mind::Tripped { t: n as f32 * DT, total: 1.2 };
        falls += count(&mut view, &mut stage, 1, Sfx::Land);
    }
    assert_eq!(falls, 1, "it falls over once");

    let mut stage = Stage::new(library());
    let piece = view.world.pieces[0].id;
    (view.world.pieces[0].kind, view.world.pieces[0].legs) = (ZombieKind::Sprinter, ZombieKind::Sprinter);
    view.world.pieces[0].mind = Mind::WindUp { attack: AttackKind::Hop, t: 0.0, total: tune::HOP.wind };
    let mut pitches = Vec::new();
    for n in 0..60 {
        let event = [Event::WindUp { piece, attack: AttackKind::Hop }];
        stage.frame(&view, if n == 0 { &event } else { &[] }, DT, &StageOptions::default());
        pitches.extend(stage.sounds().iter().filter(|s| s.sfx == Sfx::Squeak).map(|s| s.pitch));
    }
    assert!(pitches.len() == 3 && pitches.is_sorted(), "higher every time: {pitches:?}");
}

#[test]
fn the_front_page_shows_only_who_comes() {
    let world = |tryout| crate::menu::Cast::new(tryout).world;
    let boxers = |w: &World| w.pieces.iter().filter(|p| p.kind == ZombieKind::Boxer).count();
    let (own, normal) = (world(true), world(false));
    assert_eq!((boxers(&own), own.players.len()), (0, 1));
    assert_eq!(own.pieces.iter().filter(|p| p.shape == Shape::Leg).count(), 2);
    assert_eq!((boxers(&normal), normal.players.len()), (2, 2));
}

/// The vertices of everything drawn of a piece, from the point where the rules have it as it strikes: along its aim, and up.
fn drawn_from(stage: &Stage, id: PieceId, from: Vec2, aim: f32) -> Vec<(f32, f32)> {
    let store = &models().1;
    let (_, shapes) = stage.figures().find(|f| f.0 == id).expect("it is drawn");
    let ahead = vec2(aim.sin(), aim.cos());
    let points = |i: &Instance| store.positions(i.mesh).into_iter().map(|v| i.transform.transform_point3(v)).collect::<Vec<_>>();
    shapes.iter().flat_map(points).map(|v| ((vec2(v.x, v.z) - from).dot(ahead), v.y)).collect()
}

/// One piece of a Shuffler by the rules, alone with a samurai who stays `far` from it until it attacks, and then stands and takes it. `look` sees
/// every frame until it says that it has seen enough.
fn by_the_rules(parts: Parts, far: f32, mut look: impl FnMut(&Stage, &Sim, &Piece) -> bool) {
    let mut sim = Sim::new(RunConfig { scenario: Scenario::Tryout, seed: 4, ..RunConfig::default() });
    let id = sim.spawn_zombie(ZombieKind::Shuffler, Vec2::ZERO, 0.0);
    let mut stage = Stage::new(library());
    let mut stands = None;
    for n in 0..900 {
        let w = sim.world_mut();
        for p in &mut w.pieces {
            if p.id != id {
                (p.pos, p.mind) = (vec2(0.0, 40.0), Mind::Tripped { t: 0.0, total: 99.0 });
                continue;
            }
            if n == 0 {
                (p.parts, p.shape, p.mind) = (parts, cut::shape_of(parts), Mind::Roam);
            }
            if stands.is_none() || matches!(p.mind, Mind::Roam) {
                stands = Some(p.pos + vec2(0.0, far));
            }
        }
        w.players[0] = Samurai::at(stands.unwrap_or_default());
        w.players[0].shield = 9.0;
        sim.step(&[PlayerInput::default()]);
        stage.frame(&view_of(sim.world()), sim.events(), DT, &StageOptions::default());
        let p = sim.world().pieces.iter().find(|p| p.id == id).expect("still there");
        if look(&stage, &sim, p) {
            return;
        }
    }
    panic!("{parts:?} from {far} m: it never came to it");
}

const ARMLESS: Parts = Parts::HEAD_TORSO.with(Parts::LEGS);

/// How far the furthest of it is along its aim, from where the rules have it.
fn reach(stage: &Stage, p: &Piece) -> f32 {
    drawn_from(stage, p.id, p.pos, p.aim).into_iter().map(|v| v.0).fold(f32::MIN, f32::max)
}

/// How far the foot gets in a trip, and by when.
fn trip_reach(parts: Parts, far: f32) -> (f32, f32) {
    let mut best = (0.0f32, 0.0);
    by_the_rules(parts, far, |stage, _, p| {
        if let Mind::Strike { attack: AttackKind::Trip, t, .. } = p.mind {
            let got = reach(stage, p);
            if got > best.0 {
                best = (got, t);
            }
        }
        best.0 > 0.0 && matches!(p.mind, Mind::Recover { .. })
    });
    best
}

#[test]
fn the_foot_that_trips_gets_as_far_as_the_rule() {
    let rule = tune::TRIP_ARC.0;
    let reached = LEGS.map(|parts| (parts, trip_reach(parts, 0.95)));
    for (parts, (reach, t)) in reached {
        println!(
            "{parts:?}: the foot gets {reach:.2} m from the middle, {t:.3} s into the strike; the rule {rule} and {} more",
            tune::HIT_PAD
        );
    }
    for (parts, (reach, _)) in reached {
        assert!((rule..rule + tune::HIT_PAD).contains(&reach), "{parts:?}: {reach}");
    }
}

/// Where the head and the waist of a whole Shuffler without arms are, once a pose has settled: along its aim, and up.
fn butting(mind: Mind) -> [(f32, f32); 2] {
    let mut stage = Stage::new(library());
    // As it comes to it, so that getting over it knows from what.
    let strike = Mind::Strike { attack: AttackKind::Headbutt, t: 0.1, total: tune::HEADBUTT.active };
    stage.frame(&alone(ZombieKind::Shuffler, ARMLESS, strike), &[], DT, &StageOptions::default());
    frames(&mut stage, &alone(ZombieKind::Shuffler, ARMLESS, mind), 90, &StageOptions::default());
    check(stage.scene(), &format!("{mind:?}"));
    let a = &stage.actors[0];
    // The middle of the head, not the neck it turns on.
    let head = rig::J::Head as usize;
    let head = a.at[head] + a.turn[head] * Vec3::Y * 0.31;
    [head, a.at[rig::J::Torso as usize]].map(|at| (at.z + 3.0, at.y))
}

#[test]
fn a_whole_one_without_arms_leans_back_and_butts() {
    let (attack, times) = (AttackKind::Headbutt, tune::HEADBUTT);
    let [stands, _] = butting(Mind::Roam);
    let [back, hips] = butting(Mind::WindUp { attack, t: times.wind * 0.8, total: times.wind });
    let [hits, low] = butting(Mind::Strike { attack, t: times.active * 0.9, total: times.active });
    let [up, _] = butting(Mind::Recover { t: times.recover, total: times.recover });
    println!("head stands {stands:.2?}, back {back:.2?} over {hips:.2?}, hits {hits:.2?} over {low:.2?}, up again {up:.2?}");
    assert!(back.0 < stands.0 - 0.35 && back.0 < hips.0 - 0.4, "it leans back");
    assert!(hits.0 > back.0 + 0.55 && hits.1 < stands.1 - 0.2, "it comes forward and down");
    // The forehead gets there with the body, not through whom it meets.
    let touching = cut::radius_of(Shape::Whole) + tune::SAMURAI_RADIUS;
    assert!((0.2..touching - 0.3).contains(&hits.0), "{hits:?} against {touching}");
    assert!((up.0 - stands.0).abs() < 0.25 && (up.1 - stands.1).abs() < 0.25, "it gets over it");
}

#[test]
fn getting_over_a_swat_is_what_it_was() {
    // An armless one of the normal game swats: nothing of the headbutt is seen there.
    let after = |attack| {
        let mut stage = Stage::new(library());
        let strike = Mind::Strike { attack, t: 0.1, total: 0.15 };
        stage.frame(&alone(ZombieKind::Shuffler, ARMLESS, strike), &[], DT, &StageOptions::default());
        frames(&mut stage, &alone(ZombieKind::Shuffler, ARMLESS, Mind::Recover { t: 0.05, total: 0.5 }), 60, &StageOptions::default());
        stage.actors[0].turn[rig::J::Torso as usize]
    };
    let (swat, butt) = (after(AttackKind::Swat), after(AttackKind::Headbutt));
    assert!((swat * Vec3::Y).z < 0.75 && (butt * Vec3::Y).z > 0.8, "{swat} {butt}");
}

#[test]
fn the_forehead_is_there_when_it_hurts() {
    for far in [0.8, 1.0, 1.15] {
        // Air between the two of them, frame by frame from the hit on.
        let mut air = Vec::new();
        by_the_rules(ARMLESS, far, |stage, sim, p| {
            let hit = sim.events().iter().any(|e| matches!(e, Event::Dodge { piece, .. } if *piece == p.id));
            if hit || !air.is_empty() {
                assert!(matches!(p.mind, Mind::Strike { attack: AttackKind::Headbutt, .. }), "{:?}", p.mind);
                air.push(p.pos.distance(sim.world().players[0].pos) - tune::SAMURAI_RADIUS - reach(stage, p));
            }
            air.len() == 4
        });
        println!("from {far} m, air from the hit on: {air:.2?}");
        assert!(air[0] < 0.35 && air[3] < 0.0, "{air:?}");
    }
}

#[test]
fn neither_of_them_pops() {
    for (parts, far) in [(ARMLESS, 1.1), (Parts::LEG_L, 0.95), (Parts::LEG_R, 0.95)] {
        let mut before: Option<(Joints, Vec2)> = None;
        let mut worst = (0.0f32, String::new());
        let mut struck = false;
        by_the_rules(parts, far, |stage, sim, p| {
            let mut now = joints(stage, sim.world());
            now.retain(|key, _| key.0 == p.origin);
            if let Some((old, at)) = &before {
                for (key, (to, _)) in &now {
                    let step = old.get(key).map_or(0.0, |(from, _)| from.distance(*to)) - 3.0 * at.distance(p.pos);
                    if step > worst.0 {
                        worst = (step, format!("joint {} in {:?}", key.1, p.mind));
                    }
                }
            }
            before = Some((now, p.pos));
            struck |= matches!(p.mind, Mind::Strike { .. });
            struck && matches!(p.mind, Mind::Roam)
        });
        println!("{parts:?}: at most {:.2} m in a frame, {}", worst.0, worst.1);
        assert!(worst.0 < 0.45, "{worst:?}");
    }
}

/// Whoever is shouldered aside as they strike takes the blow along, and the mark on the floor says where it is; down its own lunge the mark stays. The circle
/// of a slam was announced, and stays where it is whoever is moved.
#[test]
fn the_mark_of_a_blow_goes_with_the_body_that_strikes() {
    for (kind, attack, goes) in [
        (ZombieKind::Boxer, AttackKind::Jab, true),
        (ZombieKind::Shuffler, AttackKind::Swat, true),
        (ZombieKind::Rammer, AttackKind::Slam, false),
    ] {
        let speed = if attack == AttackKind::Jab { tune::JAB.travel / tune::JAB.active } else { 0.0 };
        let mut view = alone(kind, Parts::ALL, Mind::WindUp { attack, t: 0.4, total: 0.6 });
        let mut stage = Stage::new(library());
        frames(&mut stage, &view, 1, &StageOptions::default());
        let mark = |stage: &Stage| stage.actors[0].mark;
        let from = mark(&stage);
        let way = vec2(view.world.pieces[0].aim.sin(), view.world.pieces[0].aim.cos());
        let mut strike = |stage: &mut Stage, t: f32, off: Vec2| {
            let p = &mut view.world.pieces[0];
            (p.mind, p.vel) = (Mind::Strike { attack, t, total: 0.2 }, way * speed);
            p.pos = from + way * speed * t + off;
            frames(stage, &view, 1, &StageOptions::default());
        };
        strike(&mut stage, 0.05, Vec2::ZERO);
        assert!(mark(&stage).distance(from) < 1e-3, "{attack:?}: a lunge takes no mark along");
        for (t, off) in [(0.07, way.perp() * 0.3), (0.1, way.perp() * 0.8)] {
            strike(&mut stage, t, off);
            let there = if goes { from + off } else { from };
            assert!(mark(&stage).distance(there) < 1e-3, "{attack:?}: {} and not {there}", mark(&stage));
        }
    }
}
