mod common;
use common::*;
use glam::{vec2, Vec2};
use sev_sim::cut::{choose_seam, Outcome};
use sev_sim::*;

const ARM_R_ALL: Parts = Parts::ARM_R.with(Parts::PALM_R).with(Parts::FINGERS_R);
const ARM_L_ALL: Parts = Parts::ARM_L.with(Parts::PALM_L).with(Parts::FINGERS_L);

fn masks(s: &Sim) -> Vec<Parts> {
    s.world().pieces.iter().map(|p| p.parts).collect()
}

#[test]
fn boxer_right_arm_then_waist() {
    let mut s = duel(ZombieKind::Boxer);
    // UpLeft ends at the samurai's left, which is the facing boxer's right.
    slash(&mut s, Action::Slash(Swing::UpLeft));
    assert_eq!(masks(&s), [Parts::ALL.without(ARM_R_ALL), ARM_R_ALL]);
    gather(&mut s);
    s.world_mut().pieces[1].pos = vec2(12.0, 14.0);
    slash(&mut s, Action::Slash(Swing::Left));
    let upper = Parts::HEAD_TORSO.with(ARM_L_ALL);
    assert_eq!(masks(&s), [upper, ARM_R_ALL, Parts::LEGS]);
    let shapes: Vec<_> = s.world().pieces.iter().map(|p| p.shape).collect();
    assert_eq!(shapes, [Shape::Upper, Shape::Arm, Shape::Legs]);
    assert!(s.world().pieces.iter().all(|p| p.origin == s.world().pieces[0].id));

    // A minute later all three are there and each still attacks.
    for p in &mut s.world_mut().pieces {
        p.mind = Mind::Roam;
    }
    let ids: Vec<_> = s.world().pieces.iter().map(|p| p.id).collect();
    let mut attacked = [0u32; 3];
    for _ in 0..3600 {
        s.world_mut().players[0].balance = 3;
        s.step(&[]);
        for e in s.events() {
            if let Event::WindUp { piece, attack } = e {
                if let Some(i) = ids.iter().position(|id| id == piece) {
                    attacked[i] += 1;
                    if i == 0 {
                        assert_eq!(*attack, AttackKind::Swat, "the upper still throws its punch");
                    }
                }
            }
        }
    }
    assert_eq!(masks(&s), [upper, ARM_R_ALL, Parts::LEGS]);
    assert!(attacked.iter().all(|&n| n > 0), "{attacked:?}");
}

/// Left and right are the samurai's: pin which way each swing sweeps.
#[test]
fn swings_sweep_the_way_they_are_named() {
    for (swing, first_side) in [(Swing::Left, 1.0), (Swing::Right, -1.0)] {
        let mut s = duel(ZombieKind::Shuffler);
        let second = s.spawn_zombie(ZombieKind::Shuffler, vec2(0.0, 0.0), 0.0);
        freeze(&mut s, 1);
        // Facing north, the samurai's right is +X.
        s.world_mut().pieces[0].pos = vec2(1.4, 0.3);
        s.world_mut().pieces[1].pos = vec2(-1.4, 0.3);
        let first = s.world().pieces[if first_side > 0.0 { 0 } else { 1 }].id;
        let cuts: Vec<PieceId> = slash(&mut s, Action::Slash(swing))
            .iter()
            .filter_map(|e| match e {
                Event::Cut { kept, .. } => Some(*kept),
                _ => None,
            })
            .collect();
        assert_eq!(cuts.len(), 2, "{swing:?}");
        assert_eq!(cuts[0], first, "{swing:?} with second {second}");
    }
}

#[test]
fn seam_table() {
    use Swing::*;
    let z = Vec2::ZERO;
    // The target faces +Z, so its left shoulder is at +X: a blade travelling towards +X meets the right one first.
    let axis = Vec2::X;
    let pick = |kind, parts, swing| choose_seam(kind, parts, swing, z, 0.0, axis);
    let seam = |o: Outcome| match o {
        Outcome::Cut { seam, .. } => Some(seam),
        Outcome::Bat { .. } => None,
    };
    let upper = Parts::ALL.without(Parts::LEGS);
    let arm = ARM_L_ALL;
    let sleeve = Parts::ARM_L;
    let hand = Parts::PALM_L.with(Parts::FINGERS_L);
    let k = ZombieKind::Shuffler;

    for swing in [Some(Left), Some(Right), None] {
        assert_eq!(seam(pick(k, Parts::ALL, swing)), Some(Seam::Waist));
        assert_eq!(seam(pick(k, upper, swing)), Some(Seam::Shoulder(Side::Right)));
        assert_eq!(seam(pick(k, upper.without(ARM_R_ALL), swing)), Some(Seam::Shoulder(Side::Left)));
        assert_eq!(seam(pick(k, arm, swing)), Some(Seam::Wrist(Side::Left)));
        // A hand stays in one, and a pair of legs comes apart.
        assert_eq!(seam(pick(k, Parts::LEGS, swing)), Some(Seam::Hips));
        for other in [hand, sleeve, Parts::LEG_L, Parts::LEG_R, Parts::HEAD_TORSO] {
            assert_eq!(pick(k, other, swing), Outcome::Bat { high: false, strong: false });
        }
    }
    // A boxer's wrist takes the glove off whole.
    assert_eq!(pick(ZombieKind::Boxer, arm, Some(Left)), Outcome::Cut { seam: Seam::Wrist(Side::Left), loose: hand, trip: false });
    for swing in [Some(UpLeft), Some(UpRight)] {
        assert_eq!(seam(pick(k, Parts::ALL, swing)), Some(Seam::Shoulder(Side::Left)), "end side");
        assert_eq!(seam(pick(k, Parts::ALL.without(ARM_L_ALL), swing)), Some(Seam::Shoulder(Side::Right)));
        assert_eq!(seam(pick(k, Parts::HEAD_TORSO.with(Parts::LEGS), swing)), Some(Seam::Waist));
        assert_eq!(seam(pick(k, upper, swing)), Some(Seam::Shoulder(Side::Left)));
        for other in [arm, hand, sleeve, Parts::LEGS, Parts::HEAD_TORSO] {
            assert_eq!(pick(k, other, swing), Outcome::Bat { high: true, strong: false });
        }
    }
    for swing in [Some(DownLeft), Some(DownRight)] {
        assert_eq!(pick(k, Parts::ALL, swing), Outcome::Cut { seam: Seam::Shoulder(Side::Right), loose: ARM_R_ALL, trip: true });
        assert_eq!(seam(pick(k, Parts::HEAD_TORSO.with(Parts::LEGS), swing)), Some(Seam::Waist));
        assert_eq!(seam(pick(k, upper, swing)), Some(Seam::Shoulder(Side::Right)));
        assert_eq!(seam(pick(k, arm, swing)), Some(Seam::Wrist(Side::Left)));
        assert_eq!(seam(pick(k, Parts::LEGS, swing)), Some(Seam::Hips));
        for other in [hand, sleeve, Parts::LEG_L, Parts::HEAD_TORSO] {
            assert_eq!(pick(k, other, swing), Outcome::Bat { high: false, strong: true });
        }
    }
}

#[test]
fn one_hit_per_swing_and_new_pieces_are_spared() {
    for action in [Action::Slash(Swing::Left), Action::Spin { clockwise: true }, Action::Spin { clockwise: false }] {
        let mut s = duel(ZombieKind::Shuffler);
        let events = slash(&mut s, action);
        let hits = events.iter().filter(|e| matches!(e, Event::Cut { .. } | Event::Bat { .. })).count();
        assert_eq!(hits, 1, "{action:?}");
        assert_eq!(s.world().pieces.len(), 2);
    }
}

#[test]
fn a_cut_opens_a_lane() {
    for swing in [Swing::Left, Swing::Right] {
        let mut s = duel(ZombieKind::Shuffler);
        s.step(&[act(Action::Slash(swing), 1)]);
        run(&mut s, 55);
        for p in &s.world().pieces {
            assert!(p.pos.x.abs() >= 1.0, "{swing:?} left {:?} at {}", p.shape, p.pos);
        }
    }
    // A spin clears a pocket instead.
    let mut s = duel(ZombieKind::Shuffler);
    s.step(&[act(Action::Spin { clockwise: true }, 1)]);
    run(&mut s, 55);
    for p in &s.world().pieces {
        let d = p.pos.distance(s.world().players[0].pos);
        assert!(d >= 2.2, "spin left {:?} {d} m away", p.shape);
    }
}

#[test]
fn halves_are_harmless_while_they_tumble() {
    let mut s = duel(ZombieKind::Shuffler);
    s.step(&[act(Action::Slash(Swing::Left), 1)]);
    let mut cut_at = None;
    for tick in 0..600 {
        s.world_mut().players[0].balance = 3;
        s.step(&[]);
        for e in s.events() {
            match e {
                Event::Cut { .. } => cut_at = Some(tick),
                Event::WindUp { .. } | Event::Hurt { .. } => {
                    let cut = cut_at.expect("a frozen zombie cannot attack");
                    assert!(tick - cut >= 45, "attacked {} ticks after the cut", tick - cut);
                    return;
                }
                _ => {}
            }
        }
    }
    panic!("the halves never wound up again");
}
