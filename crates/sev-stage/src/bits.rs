//! The small pieces and their large ambitions: arms, sleeves, hands, gloves, sprung palms and finger-worms.

use crate::math::*;
use crate::pose::*;
use glam::{Quat, Vec3};
use sev_sim::{Mind, Parts, Shape, ZombieKind};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub fn pose(c: &Ctx, p: &mut Pose) {
    match c.shape {
        Shape::Arm | Shape::Sleeve => loose_arm(c, p),
        Shape::Hand if matches!(c.kind, ZombieKind::Boxer | ZombieKind::Rammer) => glove(c, p),
        Shape::Hand => scuttler(c, p),
        Shape::Palm => trap(c, p),
        _ => worm(c, p),
    }
}

fn side(c: &Ctx) -> usize {
    let left = Parts::ARM_L.with(Parts::PALM_L).with(Parts::FINGERS_L);
    if c.parts.any(left) {
        LEFT
    } else {
        RIGHT
    }
}

/// A hand's rotation from where the fingers point and where the palm looks.
fn hand_turn(side: usize, fingers: Vec3, palm: Vec3) -> Quat {
    hang(fingers, palm * -out(side))
}

/// Where an arm's bones point.
struct Crook {
    elbow: Vec3,
    /// Shoulder to elbow, elbow to wrist, wrist to knuckles.
    upper: Vec3,
    fore: Vec3,
    hand: Vec3,
    palm: Vec3,
    curl: f32,
}

fn crook(c: &Ctx, p: &mut Pose, k: Crook) {
    let s = side(c);
    let [_, fore, palm, fingers] = arm_joints(s);
    let upper = hang(k.upper, Vec3::X);
    // Keep the forearm's hinge in line with the upper arm's so that it never twists.
    let lower = hang(k.fore, upper * Vec3::X);
    p.rot = upper;
    p.pos = k.elbow - upper * c.rig.at(fore);
    p.set(fore, upper.conjugate() * lower);
    p.set(palm, lower.conjugate() * hand_turn(s, k.hand, k.palm));
    p.set(fingers, rz(-out(s) * k.curl));
}

/// A direction in the forward plane, `a` above the horizon ahead; past a quarter turn it points behind.
fn up_from_ahead(a: f32) -> Vec3 {
    v3(0.0, a.sin(), a.cos())
}

/// Walks on its elbow: upper arm trailing like a tail, forearm up, hand for a head.
fn loose_arm(c: &Ctx, p: &mut Pose) {
    let sleeve = c.shape == Shape::Sleeve;
    let boxer = matches!(c.kind, ZombieKind::Boxer | ZombieKind::Rammer);
    let ground = 0.08;
    match c.mind {
        Mind::WindUp { t, total, .. } => {
            let u = t / total;
            // Perks up, looks, makes up its mind, makes a fist.
            let perk = ramp(0.0, 0.18, u);
            let mind = ramp(0.28, 0.72, u);
            let go = ease_in(span(0.88, 1.0, u));
            let shiver = (c.clock * 58.0).sin() * 0.05 * ramp(0.55, 0.8, u) * (1.0 - go);
            if boxer && !sleeve {
                // Folds up like a jack-in-the-box, glove right back.
                let fore = lerp(1.4, 2.65, mind) + shiver;
                let tail = lerp(0.35, 0.95, mind);
                crook(
                    c,
                    p,
                    Crook {
                        elbow: v3(0.0, ground, 0.12 * mind),
                        upper: -up_from_ahead(PI - tail),
                        fore: up_from_ahead(fore),
                        hand: up_from_ahead(fore - 0.2),
                        palm: up_from_ahead(fore - FRAC_PI_2),
                        curl: 0.0,
                    },
                );
                p.scale = squash(1.0 + 0.08 * perk - 0.16 * mind);
            } else {
                // Twists right round ready to scythe.
                let turn = -1.35 * mind + shiver;
                let fore = lerp(1.5, 0.75, mind);
                let look = lerp(0.5 + 0.7 * perk, 0.2, mind);
                crook(
                    c,
                    p,
                    Crook {
                        elbow: v3(0.0, ground, 0.0),
                        upper: ry(turn * 0.5) * -up_from_ahead(PI - lerp(0.35, 0.75, mind)),
                        fore: ry(turn) * up_from_ahead(fore),
                        hand: ry(turn * 0.6) * up_from_ahead(look),
                        palm: ry(turn * 0.6) * up_from_ahead(look - FRAC_PI_2),
                        curl: 1.5 * mind,
                    },
                );
            }
            p.floor = Some(0.0);
            p.stiff = 2.2;
        }
        Mind::Strike { t, total, .. } => {
            let u = t / total;
            let k = ease_out(u);
            if boxer && !sleeve {
                let fore = up_from_ahead(lerp(1.2, 0.02, ease_out(u * 1.6)));
                crook(
                    c,
                    p,
                    Crook { elbow: v3(0.0, 0.26, 0.10), upper: up_from_ahead(-0.12), fore, hand: fore, palm: Vec3::NEG_Y, curl: 0.0 },
                );
                p.scale = v3(0.94, 0.94, 1.0 + 0.20 * arch(u));
                p.floor = Some(0.14 * arch(u));
            } else {
                // Spins about the shoulder at ankle height.
                let turn = lerp(-1.35, 1.35, k);
                let along = heading(turn);
                let lag = heading(turn - 0.45 * (1.0 - u));
                let flat = Vec3::Y * 0.10;
                crook(c, p, Crook { elbow: along * 0.32 + flat, upper: along, fore: lag, hand: lag, palm: ry(turn) * Vec3::X, curl: 1.2 });
                p.floor = Some(0.02);
            }
            p.stiff = 5.0;
        }
        _ => {
            let hop_len = if sleeve { 1.0 } else { 0.8 };
            let h = (c.clock / hop_len).rem_euclid(1.0);
            let (flat, fresh) = match c.mind {
                // Flopped out on the floor, coming round towards the end.
                Mind::Tumble { t, total } => (1.0 - 0.3 * ramp(0.8, 1.0, t / total), 0.0),
                Mind::Recover { t, total } => (1.0 - ramp(0.45, 1.0, t / total), 1.0),
                _ => (1.0 - ramp(0.0, 0.45, c.awake), 1.0),
            };
            let up = 1.0 - flat;
            let moving = up * span(0.0, 0.3, c.awake);
            let air = (h * TAU).sin().max(0.0) * moving;
            let ready = ramp(0.80, 0.98, h) * moving + (1.0 - ramp(0.0, 0.06, h)) * moving;
            // Lands elbow first and the rest catches up.
            let wob = if h > 0.5 { ((h - 0.5) * 38.0).sin() * (-(h - 0.5) * 9.0).exp() } else { 0.0 } * moving;
            // Only just noticed you.
            let double_take = fresh * (1.0 - ramp(0.9, 1.3, c.awake)) * ramp(0.2, 0.5, c.awake);
            let glance = double_take * (c.awake * 9.0).sin() * 0.9 + 0.12 * c.s(1.7, 0.0) * up;
            let fore = lerp(0.12, 1.42 + 0.10 * c.s(2.1, 1.0) - 0.55 * air + 0.30 * wob - 0.25 * ready, up);
            let tail = lerp(0.03, 0.30 + 0.45 * air + 0.10 * ready - 0.15 * wob, up);
            let nod = lerp(0.0, 0.10 - 0.35 * air + 0.25 * wob, up);
            crook(
                c,
                p,
                Crook {
                    elbow: v3(0.0, ground, 0.05),
                    upper: -up_from_ahead(PI - tail),
                    fore: ry(glance * 0.3) * up_from_ahead(fore),
                    hand: ry(glance) * up_from_ahead(nod),
                    palm: ry(glance) * up_from_ahead(nod - FRAC_PI_2),
                    curl: lerp(0.3, 0.55 + 0.25 * c.s(6.0, 0.0), up),
                },
            );
            p.floor = Some(0.17 * air * if sleeve { 0.7 } else { 1.0 });
            p.scale = squash(1.0 - 0.12 * ready + 0.06 * air);
            p.stiff = 1.2;
        }
    }
}

/// A hand on tiptoe. `lean` pitches the back of the hand, `flex` is how far the fingers dig down.
fn crab(c: &Ctx, p: &mut Pose, yaw: f32, lean: f32, roll: f32, flex: f32) {
    let s = side(c);
    let turn = ry(yaw) * rz(roll);
    p.rot = turn * hand_turn(s, up_from_ahead(lean), up_from_ahead(lean - FRAC_PI_2));
    p.set(arm_joints(s)[3], rz(-out(s) * flex));
    p.pos = turn * v3(0.0, 0.16, -0.10);
    p.floor = Some(0.0);
}

/// Scuttles in bursts with stops to drum its fingers.
fn scuttler(c: &Ctx, p: &mut Pose) {
    match c.mind {
        Mind::WindUp { t, total, .. } => {
            // Rears up on its wrist with the fingers wide open.
            let u = t / total;
            let k = ramp(0.0, 0.5, u);
            let go = ease_in(span(0.88, 1.0, u));
            let shiver = (c.clock * 60.0).sin() * 0.06 * ramp(0.5, 0.8, u);
            crab(c, p, shiver, lerp(0.15, 1.45, k) - 0.5 * go, shiver, lerp(0.9, -0.55, k));
            p.pos.z -= 0.08 * k;
            p.stiff = 2.5;
        }
        Mind::Strike { t, total, .. } => {
            let k = ease_out(t / total * 1.5);
            crab(c, p, 0.0, lerp(0.9, -0.05, k), 0.0, lerp(-0.4, 1.75, k));
            p.pos.z += 0.38 * k;
            p.floor = Some(0.14 * arch(t / total));
            p.scale = v3(1.0, 1.0, 1.0 + 0.25 * arch(t / total));
            p.stiff = 5.0;
        }
        Mind::Recover { t, total } => {
            // Grabbed nothing: shakes itself off.
            let u = t / total;
            let k = 1.0 - ramp(0.5, 0.9, u);
            let shake = (t * 24.0).sin() * arch(span(0.35, 0.85, u));
            crab(c, p, 0.35 * shake, 0.10, 0.2 * shake, 0.85 + 0.75 * k);
        }
        Mind::Tumble { .. } => crab(c, p, 0.0, 0.0, 0.0, 0.25),
        _ => {
            let run = (c.clock % 1.2 < 0.7) && c.speed > 0.4;
            let up = ramp(0.0, 0.3, c.awake);
            let r = if run { 1.0 } else { 0.0 };
            let a = c.clock * 34.0 + c.seed * 9.0;
            let drum = (c.clock * 13.0).sin().max(0.0) * (1.0 - r);
            let peer = (1.0 - r) * c.s(3.0, 0.0);
            crab(
                c,
                p,
                (0.20 * a.sin() * r + 0.25 * peer) * up,
                (0.16 - 0.10 * r + 0.10 * peer) * up,
                0.24 * a.cos() * r * up,
                lerp(0.3, 0.95 + 0.28 * a.sin() * r - 0.35 * drum, up),
            );
            p.floor = Some(0.025 * (a * 2.0).sin().max(0.0) * r);
            p.stiff = 1.6;
        }
    }
}

/// A boxing glove with nobody attached. Stands on its cuff, hops, winds up, lets fly.
fn glove(c: &Ctx, p: &mut Pose) {
    let s = side(c);
    // Fist up; leaning is about the cuff.
    let fist = |lean: f32, roll: f32| rz(roll) * hand_turn(s, up_from_ahead(FRAC_PI_2 - lean), up_from_ahead(-lean));
    let h = (c.clock / 0.9).rem_euclid(1.0);
    match c.mind {
        Mind::WindUp { t, total, .. } => {
            let u = t / total;
            let k = ramp(0.0, 0.6, u);
            let go = ease_in(span(0.88, 1.0, u));
            let shiver = (c.clock * 55.0).sin() * 0.05 * ramp(0.5, 0.8, u);
            p.rot = fist(-1.05 * k + 0.6 * go, shiver);
            p.pos = v3(0.0, 0.0, -0.16 * k);
            // Swells with intent.
            p.scale = Vec3::splat(1.0 + 0.16 * k) * squash(1.0 - 0.10 * k);
            p.floor = Some(0.0);
            p.stiff = 2.5;
        }
        Mind::Strike { t, total, .. } => {
            let u = t / total;
            p.rot = fist(lerp(0.4, 1.45, ease_out(u * 2.5)), 0.0);
            p.pos = v3(0.0, 0.0, 0.05);
            p.floor = Some(0.10 + 0.10 * arch(u));
            p.scale = v3(1.05, 1.05, 1.0 + 0.35 * arch(u));
            p.stiff = 5.0;
        }
        _ => {
            let lying = match c.mind {
                Mind::Tumble { .. } => 1.0,
                Mind::Recover { t, total } => 1.0 - ramp(0.55, 0.95, t / total),
                _ => 1.0 - ramp(0.0, 0.35, c.awake),
            };
            let up = 1.0 - lying;
            let air = (h * TAU).sin().max(0.0) * up;
            let ready = ramp(0.78, 0.98, h) * up;
            let land = if h > 0.5 { (1.0 - span(0.5, 0.72, h)) * up } else { 0.0 };
            let wob = if h > 0.5 { ((h - 0.5) * 34.0).sin() * (-(h - 0.5) * 8.0).exp() } else { 0.0 } * up;
            p.rot = fist(lerp(1.5, 0.22 + 0.35 * air - 0.20 * ready + 0.18 * wob, up), 0.10 * c.s(2.0, 0.0) + 0.14 * wob);
            p.pos = v3(0.0, 0.0, -0.05);
            p.floor = Some(0.24 * air);
            p.scale = squash(1.0 + 0.14 * air - 0.20 * ready - 0.24 * land);
        }
    }
}

/// A palm on its back, open, waiting.
fn trap(c: &Ctx, p: &mut Pose) {
    let s = side(c);
    let flat = |tilt: f32, roll: f32| rz(roll) * hand_turn(s, up_from_ahead(tilt), up_from_ahead(tilt + FRAC_PI_2));
    match c.mind {
        Mind::WindUp { t, total, .. } => {
            // Both ends come up like jaws, quivering.
            let u = t / total;
            let k = ramp(0.0, 0.3, u);
            let quiver = (c.clock * 70.0).sin() * 0.10 * (0.3 + 0.7 * u);
            p.rot = flat(0.95 * k + quiver, quiver * 0.6);
            p.pos = v3(0.0, 0.05, -0.06);
            p.scale = squash(1.0 + 0.12 * k);
            p.floor = Some(0.015 * (c.clock * 70.0).cos().max(0.0));
            p.stiff = 2.5;
        }
        Mind::Strike { t, total, .. } => {
            // Snaps right over.
            let u = t / total;
            p.rot = flat(lerp(0.95, PI - 0.15, ease_out(u * 1.3)), 0.0);
            p.pos = v3(0.0, 0.05, 0.0);
            p.floor = Some(0.42 * arch(u));
            p.scale = Vec3::splat(1.0 + 0.35 * arch(u));
            p.stiff = 5.0;
        }
        Mind::Recover { t, total } => {
            let u = t / total;
            // Lies face down, sulks, flips itself back.
            let flip = ramp(0.62, 0.86, u);
            p.rot = flat(lerp(PI - 0.1, 0.0, flip), 0.0);
            p.pos = v3(0.0, 0.05, -0.06);
            p.floor = Some(0.16 * arch(span(0.62, 0.86, u)));
        }
        _ => {
            let hopping = c.clock % 2.6 / 0.35;
            let up = if matches!(c.mind, Mind::Roam) { ramp(0.0, 0.3, c.awake) } else { 0.0 };
            let hop = if hopping < 1.0 { arch(hopping) * up } else { 0.0 };
            let twitch = (1.0 - span(0.0, 0.12, (c.clock * 0.9 + c.seed).fract())) * up;
            p.rot = flat(0.14 + 0.5 * hop + 0.18 * twitch, 0.06 * c.s(1.4, 0.0));
            p.pos = v3(0.0, 0.05, -0.06);
            p.floor = Some(0.20 * hop);
            p.scale = squash(1.0 + 0.2 * hop);
        }
    }
}

/// Four fingers in a row that have decided to be a caterpillar.
fn worm(c: &Ctx, p: &mut Pose) {
    let s = side(c);
    // Tips first, nails up.
    let crawl = |pitch: f32, yaw: f32, roll: f32| ry(yaw) * hand_turn(s, up_from_ahead(pitch), up_from_ahead(pitch - FRAC_PI_2)) * ry(roll);
    match c.mind {
        Mind::WindUp { t, total, .. } => {
            // Sits up and coils: shorter and shorter, shaking harder and harder.
            let u = t / total;
            let k = ramp(0.0, 0.35, u);
            let coil = ramp(0.25, 0.9, u);
            let shiver = (c.clock * 62.0).sin() * 0.10 * coil;
            p.rot = crawl(1.62 * k, shiver, shiver);
            p.pos = v3(0.0, 0.05, -0.04);
            // Swells as it shortens, so that it stays easy to see.
            p.scale = squash(1.0 + 0.45 * k - 0.70 * coil) * (1.0 + 0.30 * k);
            p.set(arm_joints(s)[3], rz(-out(s) * (0.55 * coil - 0.25 * k)));
            p.floor = Some(0.0);
            p.stiff = 2.5;
        }
        Mind::Strike { t, total, .. } => {
            let u = t / total;
            p.rot = crawl(lerp(0.55, -0.45, u), 0.0, u * TAU * 1.5);
            p.pos = v3(0.0, 0.05, -0.1);
            p.floor = Some(0.05 + 0.42 * arch(u));
            p.scale = v3(0.86, 0.86, 1.0 + 0.55 * arch(u));
            p.stiff = 6.0;
        }
        Mind::Recover { t, total } => {
            // Landed on its back: kicks, then rolls over.
            let u = t / total;
            let over = 1.0 - ramp(0.6, 0.85, u);
            p.rot = crawl(0.05 + 0.25 * (t * 22.0).sin().max(0.0) * over, 0.4 * (t * 9.0).sin() * over, PI * over);
            p.pos = v3(0.0, 0.05, -0.08);
            p.floor = Some(0.08 * arch(span(0.6, 0.85, u)));
        }
        _ => {
            let go = span(0.05, 0.5, c.speed) * ramp(0.0, 0.3, c.awake);
            let a = c.walk * TAU;
            // Bunches up behind, stretches out in front.
            let bunch = a.sin() * go;
            p.rot = crawl(0.10 + 0.32 * bunch.max(0.0) - 0.12 * go, 0.30 * (a * 0.5).sin() * go, 0.12 * (a * 0.5).cos() * go);
            p.pos = v3(0.0, 0.05, -0.08 + 0.05 * a.cos() * go);
            p.scale = v3(1.0 + 0.08 * bunch, 1.0 + 0.45 * bunch.max(0.0), 1.0 - 0.30 * bunch);
            p.floor = Some(0.0);
        }
    }
}
