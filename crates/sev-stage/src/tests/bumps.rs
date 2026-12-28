//! A shoulder into somebody: seen on both, heard once, felt by whose it is, and never taken for being hurt.

use super::*;
use sev_sim::tune::BUMP_REST;

/// One samurai at rest and somebody a shoulder's breadth to the east of them.
fn beside(kind: ZombieKind, parts: Parts) -> Sim {
    let mut sim = quiet(2);
    let at = sim.world().players[0].pos;
    become_(&mut sim, kind, parts, at + vec2(0.9, 0.0));
    let world = sim.world_mut();
    world.players[1].pos = at + vec2(-6.0, 0.0);
    world.pieces.truncate(1);
    (world.pieces[0].mind, world.pieces[0].vel) = (Mind::Roam, Vec2::ZERO);
    sim
}

fn bumped(world: &World, player: u8, hard: f32, rolled: bool) -> Event {
    let p = &world.pieces[0];
    Event::Bumped { player, piece: p.id, at: p.pos - vec2(0.4, 0.0), hard, rolled }
}

/// The picture after so many frames, with and without the event in the first of them.
fn with_and_without(sim: &Sim, event: Event, n: u32) -> [Stage; 2] {
    [true, false].map(|told| {
        let mut stage = Stage::new(library());
        let view = view_of(sim.world());
        frames(&mut stage, &view, 90, &StageOptions::default());
        let events = if told { vec![event] } else { Vec::new() };
        stage.frame(&view, &events, DT, &StageOptions::default());
        frames(&mut stage, &view, n, &StageOptions::default());
        stage
    })
}

#[test]
fn whoever_is_bumped_into_leans_away_and_steps_and_the_shoulder_goes_in() {
    for (kind, parts, least) in [
        (ZombieKind::Shuffler, Parts::ALL, 0.12),
        (ZombieKind::Sprinter, Parts::ALL, 0.12),
        (ZombieKind::Shuffler, Parts::ALL.without(Parts::LEGS), 0.03),
        (ZombieKind::Shuffler, Parts::LEGS, 0.03),
        (ZombieKind::Rammer, Parts::ALL, 0.01),
    ] {
        let sim = beside(kind, parts);
        let event = bumped(sim.world(), 0, 5.0, false);
        let (mut most, mut stride, mut chest) = (0.0f32, 0.0f32, 0.0f32);
        for n in [2, 5, 8, 11, 14] {
            let [with, without] = with_and_without(&sim, event, n);
            let top = if parts.has(Parts::HEAD_TORSO) { rig::J::Head } else { rig::J::Pelvis };
            let at = |s: &Stage, j| s.actors[0].joint(j).expect("a joint");
            most = most.max((at(&with, top) - at(&without, top)).x);
            if parts.has(Parts::LEGS) {
                for j in [rig::J::FootL, rig::J::FootR] {
                    stride = stride.max((at(&with, j) - at(&without, j)).x);
                }
            }
            let body = |s: &Stage| s.heroes[0].at[rig::H::Head as usize];
            chest = chest.max((body(&with) - body(&without)).x);
        }
        println!("{kind:?} {:?}: leans {most:.3} m, steps {stride:.3} m, the samurai {chest:.3} m in", sim.world().pieces[0].shape);
        assert!(most > least, "{kind:?}: {most}");
        assert!(chest > 0.04, "{chest}");
        let steps = parts.has(Parts::LEGS) && kind != ZombieKind::Rammer;
        assert_eq!(stride > 0.12, steps, "{kind:?}: {stride}");
        // And it is over soon.
        let [with, without] = with_and_without(&sim, event, 45);
        for (a, b) in joints(&with, sim.world()).iter().zip(&joints(&without, sim.world())) {
            assert!(a.1 .0.distance(b.1 .0) < 0.02, "{kind:?}: {:?}", a.0);
        }
    }
}

/// No joint of either jumps as it begins or ends, not even if a blow begins in the middle of it.
#[test]
fn a_bump_never_pops() {
    let mut sim = beside(ZombieKind::Shuffler, Parts::ALL);
    let mut stage = Stage::new(library());
    frames(&mut stage, &view_of(sim.world()), 90, &StageOptions::default());
    let mut last: Option<(Vec<Vec3>, Vec<Vec3>)> = None;
    let mut worst = 0.0f32;
    for n in 0..240 {
        let events = if n % 60 == 0 { vec![bumped(sim.world(), 0, 6.0, n % 120 == 0)] } else { Vec::new() };
        if n == 126 {
            sim.world_mut().pieces[0].mind = Mind::WindUp { attack: AttackKind::Swat, t: 0.0, total: 0.6 };
        }
        stage.frame(&view_of(sim.world()), &events, DT, &StageOptions::default());
        let now = (stage.actors[0].at.to_vec(), stage.heroes[0].at.to_vec());
        if let Some(before) = &last {
            for (a, b) in now.0.iter().zip(&before.0).chain(now.1.iter().zip(&before.1)) {
                worst = worst.max(a.distance(*b));
            }
        }
        last = Some(now);
    }
    println!("at most {worst:.3} m in a picture");
    assert!(worst < 0.13, "{worst}");
}

#[test]
fn a_bump_is_heard_once_and_only_the_own_one_is_felt() {
    let sim = beside(ZombieKind::Shuffler, Parts::ALL);
    let view = view_of(sim.world());
    let own = bumped(sim.world(), 0, 5.0, false);
    let land = |s: &Stage| s.sounds().iter().find(|s| s.sfx == Sfx::Land).copied();
    let told = |events: &[Event]| {
        let mut stage = Stage::new(library());
        frames(&mut stage, &view, 90, &StageOptions::default());
        stage.frame(&view, events, DT, &StageOptions::default());
        stage
    };
    let mut stage = told(&[own]);
    let first = land(&stage).expect("a thud");
    assert_eq!(stage.rumble(), Some(Rumble::Bump));
    // The same again before its time, by the host's word for instance: neither heard nor felt.
    let again = (1..(BUMP_REST / DT) as u32 - 3).any(|_| {
        stage.frame(&view, &[own], DT, &StageOptions::default());
        land(&stage).is_some() || stage.rumble().is_some()
    });
    assert!(!again);
    frames(&mut stage, &view, 4, &StageOptions::default());
    stage.frame(&view, &[own], DT, &StageOptions::default());
    assert!(land(&stage).is_some() && stage.rumble().is_some(), "and after it, it is");
    // Harder is louder, and a roll is stronger and felt so.
    let soft = land(&told(&[bumped(sim.world(), 0, 1.2, false)])).expect("a thud");
    let rolled = told(&[bumped(sim.world(), 0, 5.0, true)]);
    assert!(soft.gain < first.gain && first.gain < land(&rolled).expect("a thud").gain);
    assert_eq!(rolled.rumble(), Some(Rumble::Shoulder));
    assert!(Rumble::Bump < Rumble::Shoulder && Rumble::Shoulder < Rumble::Light);
    // Somebody else's is heard, more quietly, and not felt.
    let other = told(&[bumped(sim.world(), 1, 5.0, true)]);
    assert!(land(&other).expect("a thud").gain < land(&rolled).expect("a thud").gain);
    assert_eq!(other.rumble(), None);
    // Heavier bodies are lower.
    let rammer = beside(ZombieKind::Rammer, Parts::ALL);
    let mut stage = Stage::new(library());
    stage.frame(&view_of(rammer.world()), &[bumped(rammer.world(), 0, 5.0, false)], DT, &StageOptions::default());
    assert!(land(&stage).expect("a thud").pitch < first.pitch - 0.05);
}

#[test]
fn what_is_kicked_aside_taps_and_is_not_felt() {
    let hand = Parts::PALM_L.with(Parts::FINGERS_L);
    for parts in [Parts::LEG_L, Parts::ARM_L, hand] {
        let sim = beside(ZombieKind::Shuffler, parts);
        let mut stage = Stage::new(library());
        let view = view_of(sim.world());
        stage.frame(&view, &[bumped(sim.world(), 0, 5.0, false)], DT, &StageOptions::default());
        let tap = stage.sounds().iter().find(|s| s.sfx == Sfx::Land).copied().expect("a tap");
        assert!(tap.gain < 0.25 && tap.pitch > 1.35, "{tap:?}");
        assert_eq!(stage.rumble(), None);
        // It does not keep a real one waiting.
        let mut real = sim.world().clone();
        (real.pieces[0].parts, real.pieces[0].shape) = (Parts::ALL, Shape::Whole);
        frames(&mut stage, &view, 5, &StageOptions::default());
        stage.frame(&view_of(&real), &[bumped(&real, 0, 5.0, false)], DT, &StageOptions::default());
        assert_eq!(stage.rumble(), Some(Rumble::Bump));
    }
}

#[test]
fn a_bump_is_nothing_like_being_hurt() {
    let sim = beside(ZombieKind::Shuffler, Parts::ALL);
    let piece = sim.world().pieces[0].id;
    let [with, without] = with_and_without(&sim, bumped(sim.world(), 0, 7.6, true), 0);
    let [hurt, _] = with_and_without(&sim, Event::Hurt { player: 0, piece, balance: 2 }, 0);
    let flash = |s: &Stage| s.scene().instances.iter().map(|i| i.flash).fold(0.0, f32::max);
    assert!(flash(&hurt) > flash(&without) + 0.1 && flash(&with) == flash(&without));
    assert_eq!(with.jolt, without.jolt);
    assert!(hurt.jolt > 0.0);
    assert!(with.scene().camera.eye.distance(without.scene().camera.eye) < 1e-4, "the camera stays");
    for sfx in [Sfx::Hurt, Sfx::Punch, Sfx::Snag, Sfx::Bat] {
        assert!(!heard(&with, sfx), "{sfx:?}");
    }
    assert!(with.rumble() < Some(Rumble::Light) && hurt.rumble() == Some(Rumble::Heavy));
}
