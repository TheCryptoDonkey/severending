//! Bodies of two kinds: any torso on any legs, sewn together with a thread.

use super::tryout::model;
use super::*;
use rig::{ABOVE, J};

const FIVE: [ZombieKind; 5] = [ZombieKind::Shuffler, ZombieKind::Sprinter, ZombieKind::Rammer, ZombieKind::Lobber, ZombieKind::Stitcher];
const UPPER: Parts = Parts::ALL.without(Parts::LEGS);

/// One body of two kinds, alone, some way off the samurai.
fn sewn(torso: ZombieKind, legs: ZombieKind, mind: Mind) -> View {
    let mut sim = quiet(1);
    become_(&mut sim, torso, Parts::ALL, vec2(0.0, -3.0));
    let w = sim.world_mut();
    w.players[0].pos = vec2(0.0, 9.0);
    (w.pieces[0].legs, w.pieces[0].mind) = (legs, mind);
    view_of(w)
}

fn pairs() -> impl Iterator<Item = (ZombieKind, ZombieKind)> {
    FIVE.into_iter().flat_map(|t| FIVE.into_iter().map(move |l| (t, l)))
}

fn meshes(kind: ZombieKind, keep: impl Fn(&str) -> bool) -> BTreeSet<u32> {
    model(kind).nodes.iter().filter(|n| keep(&n.name)).filter_map(|n| n.mesh).map(|m| m.0).collect()
}

/// All it is at in turn: walks at `speed`, and whatever a torso does to somebody.
fn minds() -> Vec<(&'static str, f32, Mind)> {
    let (wind, hit) =
        (|attack, total| Mind::WindUp { attack, t: total * 0.7, total }, |attack| Mind::Strike { attack, t: 0.08, total: 0.2 });
    vec![
        ("walks", 1.3, Mind::Roam),
        ("winds up", 0.0, wind(AttackKind::Swat, 0.8)),
        ("swats", 0.0, hit(AttackKind::Swat)),
        ("winds up a headbutt", 0.0, wind(AttackKind::Headbutt, 0.9)),
        ("gets over it", 0.0, Mind::Recover { t: 0.3, total: 0.8 }),
        ("lies", 0.0, Mind::Tripped { t: 0.6, total: 1.4 }),
        ("reels", 0.0, Mind::Tumble { t: 0.3, total: 0.8 }),
    ]
}

/// 25 of 25: the torso is the torso's kind and all below it the legs' kind, whatever it is at, both at one waist; and a thread where they are of two.
#[test]
fn any_torso_stands_on_any_legs() {
    let mut off = Vec::new();
    for (torso, legs) in pairs() {
        let head = |n: &str| ["head", "eyelid", "jaw"].iter().any(|h| n.starts_with(h));
        let above = meshes(torso, |n| parts_of_node(n).is_some_and(|p| UPPER.has(p)) && !head(n));
        let below = meshes(legs, |n| parts_of_node(n).is_some_and(|p| p.any(Parts::LEGS)));
        let heads = meshes(torso, head);
        let thread = meshes(torso, |n| n == "seam_waist");
        assert!(above.len() == 9 && below.len() == 7 && thread.len() == 1, "{torso:?} {legs:?}: {above:?} {below:?} {thread:?}");
        for (what, speed, mind) in minds() {
            let mut view = sewn(torso, legs, mind);
            view.world.pieces[0].vel = vec2(0.0, speed);
            let mut stage = Stage::new(library());
            for _ in 0..40 {
                view.world.pieces[0].pos.y += speed * DT;
                frames(&mut stage, &view, 1, &StageOptions::default());
            }
            let shown: BTreeSet<u32> = stage.scene().instances.iter().filter(|i| i.outfit > 0).map(|i| i.mesh.0).collect();
            let what = format!("{torso:?} on {legs:?} {what}");
            assert!(above.is_subset(&shown) && below.is_subset(&shown), "{what}");
            assert_eq!(shown.intersection(&heads).count(), 4, "{what}: one head, its jaw and its lids");
            let rest: BTreeSet<u32> =
                shown.iter().filter(|m| !above.contains(m) && !below.contains(m) && !heads.contains(m)).copied().collect();
            assert_eq!(rest, if torso == legs { BTreeSet::new() } else { thread.clone() }, "{what}");
            // Each half wears the clothes of its kind.
            for i in stage.scene().instances.iter().filter(|i| i.outfit > 0) {
                let kind = if below.contains(&i.mesh.0) { legs } else { torso };
                assert_eq!((i.outfit as usize - 1) / paint::OUTFITS, rig::row(kind), "{what}");
            }
            let a = &stage.actors[0];
            let gap = a.at[J::Torso as usize].distance(a.at[J::Pelvis as usize]);
            assert!(gap < 0.005, "{what}: {gap:.3} m between its halves");
            // On the floor, not in it and not above it.
            let low = [J::FootL, J::FootR].map(|f| {
                let rig = &stage.zombies[rig::body((torso, legs))];
                let f = f as usize;
                let soles = rig.bumps.iter().filter(|b| b.joint == f).map(|b| (a.at[f] + a.turn[f] * b.at).y - b.r);
                soles.fold(f32::MAX, f32::min)
            });
            if !what.ends_with("lies") {
                let low = low[0].min(low[1]);
                // A jogger has both off it for a moment.
                let most = if speed > 0.0 { 0.16 } else { 0.06 };
                if !(-0.05..most).contains(&low) {
                    off.push(format!("{what}: its lower foot is {low:.3} m off the floor"));
                }
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// The steps are those of the legs: the same ones under any torso, and as long as their own kind's.
#[test]
fn hips_and_legs_walk_alike_under_any_torso() {
    for legs in FIVE {
        let walk = |torso: ZombieKind| {
            let mut view = sewn(torso, legs, Mind::Roam);
            view.world.pieces[0].vel = vec2(0.0, 1.4);
            let mut stage = Stage::new(library());
            let mut seen = Vec::new();
            for _ in 0..90 {
                view.world.pieces[0].pos.y += 1.4 * DT;
                frames(&mut stage, &view, 1, &StageOptions::default());
                seen.push((stage.actors[0].at, stage.actors[0].turn));
            }
            seen
        };
        let own = walk(legs);
        for torso in FIVE.into_iter().filter(|t| *t != legs) {
            let seen = walk(torso);
            for (n, (a, b)) in own.iter().zip(&seen).enumerate() {
                for j in 0..ABOVE {
                    let off = a.0[j].distance(b.0[j]);
                    assert!(off < 1e-3, "{torso:?} on {legs:?}, picture {n}: joint {j} is {off:.3} m from where its own kind has it");
                }
            }
            // And what is on them is not a {legs} any more.
            let turned = own.iter().zip(&seen).map(|(a, b)| a.1[J::UpperR as usize].angle_between(b.1[J::UpperR as usize]));
            assert!(turned.fold(0.0, f32::max) > 0.2, "{torso:?} on {legs:?} swings its arms as {legs:?}s do");
        }
    }
}

/// Cut through the waist, both halves go on from where they were, and either is a whole kind again; put together, they come from where they lay.
#[test]
fn a_body_of_two_kinds_comes_apart_at_its_thread_and_goes_together_again() {
    for (torso, legs) in pairs().filter(|(t, l)| t != l) {
        let thread = meshes(torso, |n| n == "seam_waist");
        let sewn_up = |stage: &Stage| stage.scene().instances.iter().any(|i| thread.contains(&i.mesh.0));
        let mut view = sewn(torso, legs, Mind::Roam);
        let mut stage = Stage::new(library());
        for _ in 0..50 {
            view.world.pieces[0].pos.y += 1.2 * DT;
            frames(&mut stage, &view, 1, &StageOptions::default());
        }
        assert!(sewn_up(&stage));
        let before = stage.actors[0].at;
        let whole = view.world.pieces[0].clone();
        let mut other = whole.clone();
        (other.id, other.kind, other.legs, other.parts, other.shape) = (900, legs, legs, Parts::LEGS, Shape::Legs);
        other.mind = Mind::Tumble { t: 0.0, total: 0.7 };
        let p = &mut view.world.pieces[0];
        (p.legs, p.parts, p.shape, p.mind) = (torso, UPPER, Shape::Upper, other.mind);
        view.world.pieces.push(other);
        frames(&mut stage, &view, 1, &StageOptions::default());
        let what = format!("{torso:?} on {legs:?}");
        for (j, was) in before.iter().enumerate().take(rig::JN) {
            let a = &stage.actors[usize::from(j < ABOVE)];
            let leap = a.at[j].distance(*was);
            assert!(leap < 0.05, "{what}: joint {j} leaps {leap:.2} m at the cut");
        }
        assert!(!sewn_up(&stage), "{what}: a thread round half a body");
        assert_eq!((stage.actors[1].kind, stage.actors[1].legs), (legs, legs));
        // Apart, and together again.
        for n in 0..70 {
            view.world.pieces[1].pos.x += 0.02;
            view.world.pieces.iter_mut().for_each(|p| p.mind = if n > 40 { Mind::Tripped { t: 0.5, total: 9.0 } } else { p.mind });
            frames(&mut stage, &view, 1, &StageOptions::default());
        }
        let lay = stage.actors[1].at[J::ShinL as usize];
        view.world.pieces.truncate(1);
        let at = view.world.pieces[0].pos;
        view.world.pieces[0] = whole;
        (view.world.pieces[0].pos, view.world.pieces[0].mind) = (at, Mind::Tripped { t: 0.3, total: 1.2 });
        frames(&mut stage, &view, 1, &StageOptions::default());
        let off = stage.actors[0].at[J::ShinL as usize].distance(lay);
        assert!(off < 0.15, "{what}: the legs come from {off:.2} m beside where they lay");
        assert!(!sewn_up(&stage), "{what}: sewn before they have met");
        frames(&mut stage, &view, 40, &StageOptions::default());
        assert!(sewn_up(&stage), "{what}: not sewn");
    }
}
