//! What only the three new kinds do: the Rammer's stomp, its run and its slam, the Lobber's stroll and its wind-up, the Stitcher at its thread.
//! Legs are asked for by where the feet go, so that each of these works on the legs of any kind.

use crate::math::*;
use crate::pose::*;
use crate::rig::J;
use crate::zombie::{foot, hands_on_knees, prone, stand, walking_feet};
use glam::Vec3;
use sev_sim::{tune, Parts, Shape};
use std::f32::consts::{PI, TAU};

// The Rammer.

/// Its wrists this high, its fists nearly touch the floor.
const KNUCKLES: f32 = 0.46;

/// A fist hanging from its long arm, wrist at `at`.
fn fist(c: &Ctx, p: &mut Pose, side: usize, at: Vec3) {
    let s = out(side);
    reach(c.rig, p, side, at, v3(s, 0.25, -0.5));
    lay_hand(p, side, v3(-s * 0.15, -1.0, 0.15), v3(-s, 0.0, 0.1));
}

/// Wide, slow, all its weight from one foot over to the other, and its fists swing along just off the floor.
pub fn stomp(c: &Ctx, p: &mut Pose) {
    let w = c.walk;
    let a = w * TAU;
    let go = span(0.1, 1.0, c.speed);
    // Over whichever foot is down.
    let over = (a - 2.0).cos() * go;
    // Each step comes down like a sack.
    let thud = (-7.0 * (w * 2.0).rem_euclid(1.0)).exp() * go;
    let idle = c.s(1.0, 0.0) * (1.0 - go);
    let mut feet = walking_feet(c, [w, w + 0.5], [0.64, 0.64], [0.15, 0.15], 0.25, 0.28);
    feet.iter_mut().for_each(|f| f.pitch = f.pitch.clamp(-0.10, 0.40));
    stand(p, c, 0.05 + 0.05 * thud, v3(0.10 * over + 0.02 * idle, 0.0, 0.0));
    p.set(J::Pelvis, rz(-0.08 * over) * ry(-0.14 * a.cos() * go));
    legs(c.rig, p, feet, 0.7);
    p.set(J::Torso, ry(0.18 * a.cos() * go) * rz(-0.17 * over + 0.02 * idle) * rx(0.18 + 0.08 * thud));
    track(p, c, rx(-0.10 + 0.14 * thud) * rz(0.08 * over), 0.7);
    for side in [LEFT, RIGHT] {
        let swing = (a + side as f32 * PI + PI).cos() * go;
        let at = v3(out(side) * 0.74 + 0.10 * over, KNUCKLES + 0.09 * swing.abs() - 0.03 * thud, 0.12 + 0.34 * swing);
        fist(c, p, side, at);
    }
    face(p, c, 0.20 + 0.3 * thud, [0.25, 0.25]);
}

/// Head down and one foot back along the floor, and once more; then it sits back on its heels.
pub fn load_ram(c: &Ctx, p: &mut Pose, u: f32) {
    let low = ramp(0.0, 0.20, u);
    let scrape = span(0.14, 0.80, u) * 2.0;
    let k = if scrape < 2.0 { scrape.fract() } else { 0.0 };
    // Back along the floor, then up and round to the front.
    let z = if k < 0.55 { lerp(0.16, -0.50, smooth(k / 0.55)) } else { lerp(-0.50, 0.16, smooth((k - 0.55) / 0.45)) };
    let up = 0.20 * arch(span(0.55, 1.0, k));
    let nod = arch(span(0.0, 0.75, k));
    let set = ramp(0.80, 0.92, u);
    let go = ease_in(span(0.94, 1.0, u));
    let shiver = (c.clock * 50.0).sin() * 0.012 * set;
    stand(p, c, 0.10 * low + 0.05 * nod + 0.08 * set, v3(0.06 * low + shiver, 0.0, -0.06 * low - 0.18 * set + 0.24 * go));
    p.set(J::Pelvis, rx(0.25 * low));
    let feet = [foot(v3(0.27, 0.0, 0.16 * low), 0.0, 0.3), foot(v3(-0.25, up, z * low), 0.30 * low + 0.5 * arch(span(0.5, 0.9, k)), -0.25)];
    legs(c.rig, p, feet, 0.6);
    p.set(J::Torso, rx(0.18 + 0.32 * low + 0.24 * nod + 0.16 * set));
    // Up between the two nods, to see that you are still there; forehead first at the end.
    p.set(J::Head, rx(-0.45 * low + 0.60 * nod + 0.55 * set));
    for side in [LEFT, RIGHT] {
        arm(p, side, 0.45 - 0.75 * low - 0.35 * set, 0.30 + 0.20 * low, 0.0, 0.35 + 0.45 * low);
        hand(p, side, 0.0, 0.0);
    }
    p.stiff = 2.0;
    face(p, c, 0.15 + 0.35 * nod + 0.4 * set, [-0.2, -0.2]);
}

/// Forehead first and everything else after it, in heavy steps.
pub fn ram(c: &Ctx, p: &mut Pose, t: f32) {
    let a = c.walk * TAU;
    let start = ease_out(t / 0.22);
    let thud = (-5.0 * (c.walk * 2.0).rem_euclid(1.0)).exp();
    let over = (a - 1.6).cos();
    let feet = [LEFT, RIGHT].map(|side| {
        let s = step(c.walk + side as f32 * 0.5, 0.40, c.stride, 0.20);
        foot(v3(out(side) * 0.18, s.up * start, (s.along - 0.10) * start), s.pitch * start, out(side) * 0.10)
    });
    stand(p, c, 0.12 + 0.06 * thud, v3(0.05 * over, 0.0, 0.02));
    p.set(J::Pelvis, ry(-0.20 * a.cos()) * rx(0.30 * start));
    legs(c.rig, p, feet, 0.3);
    p.set(J::Torso, rx(0.45 + 0.50 * start + 0.08 * thud) * rz(-0.12 * over));
    p.set(J::Head, rx(0.15 * start - 0.10 * thud));
    for side in [LEFT, RIGHT] {
        // Carried behind, out to the sides, thrown up at every step.
        arm(p, side, -0.35 * start + 0.18 * (a + side as f32 * PI).sin(), 0.55 + 0.12 * thud, 0.0, 0.30);
        hand(p, side, 0.0, 0.0);
    }
    p.stiff = 1.8;
    face(p, c, 0.65 + 0.3 * thud, [-0.3, -0.3]);
}

/// Bent over, hands on its knees. If it has run into something hard, its head goes round as well.
pub fn winded(c: &Ctx, p: &mut Pose, t: f32, total: f32) {
    let u = t / total;
    let k = ramp(0.0, 0.12, u) * (1.0 - ramp(0.82, 1.0, u));
    let breath = (t * 6.5).sin();
    let dizzy = k * span(tune::RAM.recover + 0.1, tune::RAM_STUNNED, total);
    stand(p, c, 0.06 + 0.12 * k, v3(0.08 * dizzy * (t * 4.0).sin(), 0.0, -0.10 * k));
    p.set(J::Pelvis, rx(0.35 * k));
    legs(c.rig, p, [LEFT, RIGHT].map(|side| foot(v3(out(side) * 0.27, 0.0, 0.02), 0.0, out(side) * 0.35)), 0.7);
    p.set(J::Torso, rx(0.18 + (0.66 + 0.09 * breath) * k) * rz(0.14 * dizzy * (t * 4.0).cos()));
    p.set(J::Head, rz(0.55 * dizzy * (t * 5.0).sin()) * rx(-0.20 * k + 0.30 * dizzy * (t * 5.0).cos() + 0.08 * breath * k));
    hands_on_knees(c, p, k);
    p.scale = squash(1.0 + 0.03 * breath * k);
    p.stiff = 1.2;
    face(p, c, 0.5 + 0.35 * breath * k, [0.45 + 0.2 * dizzy, 0.45]);
}

/// Both fists on the floor in front, or the one it has.
fn fists_down(c: &Ctx, p: &mut Pose) {
    let whole = c.shape == Shape::Whole;
    if whole {
        stand(p, c, 0.24, v3(0.0, 0.0, -0.04));
        p.set(J::Pelvis, rx(0.35));
        legs(c.rig, p, [LEFT, RIGHT].map(|side| foot(v3(out(side) * 0.30, 0.0, -0.06), 0.0, out(side) * 0.35)), 0.7);
        p.set(J::Torso, rx(0.85));
        p.set(J::Head, rx(-0.35));
    } else {
        prone(c, p, 0.75);
        p.floor = Some(0.0);
        p.set(J::Head, rx(-0.30));
    }
    let both = c.parts.has(Parts::ARM_L.with(Parts::ARM_R));
    for side in [LEFT, RIGHT] {
        let x = if both { 0.22 } else { 0.05 };
        fist(c, p, side, v3(out(side) * x, KNUCKLES - 0.05, if whole { 0.72 } else { 0.62 }));
    }
    face(p, c, 0.7, [0.6, 0.6]);
}

/// Up go the fists as far as they get, it hangs there, and in the last moment of the wind-up it comes down: the blow lands with the strike, though the
/// arms are three pictures behind what they are asked for.
pub fn load_slam(c: &Ctx, p: &mut Pose, u: f32) {
    let up = ramp(0.0, 0.48, u);
    let go = ease_in(span(0.82, 0.94, u));
    let shiver = (c.clock * 48.0).sin() * 0.03 * ramp(0.5, 0.75, u) * (1.0 - go);
    let lean = lerp(0.20, -0.42, up) + shiver;
    if c.shape == Shape::Whole {
        // On tiptoe.
        stand(p, c, 0.06 - 0.09 * up, v3(0.0, 0.0, -0.06 * up));
        p.set(J::Pelvis, rx(-0.12 * up));
        legs(c.rig, p, [LEFT, RIGHT].map(|side| foot(v3(out(side) * 0.27, 0.0, 0.0), 0.5 * up, out(side) * 0.3)), 0.5);
        p.set(J::Torso, rx(lean));
    } else {
        prone(c, p, lerp(0.9, 0.0, up) + shiver);
        p.floor = Some(0.0);
    }
    p.set(J::Head, rx(0.30 * up));
    for side in [LEFT, RIGHT] {
        arm(p, side, lerp(0.4, 2.75, up), lerp(0.3, 0.42, up), 0.0, lerp(0.5, 0.35, up));
        hand(p, side, 0.0, 0.0);
    }
    face(p, c, 0.2 + 0.7 * up, [-0.25, -0.25]);
    if go > 0.0 {
        let mut down = Pose::default();
        fists_down(c, &mut down);
        p.towards(&down, go);
    }
    p.stiff = lerp(2.2, 6.0, go);
}

/// They stay down.
pub fn slam(c: &Ctx, p: &mut Pose, u: f32) {
    fists_down(c, p);
    p.scale = squash(1.0 - 0.12 * arch(u.min(1.0)));
    p.stiff = 6.0;
}

/// And come up again slowly, one breath at a time.
pub fn slammed(c: &Ctx, p: &mut Pose, u: f32, rest: impl Fn(&Ctx, &mut Pose)) {
    rest(c, p);
    let mut down = Pose::default();
    fists_down(c, &mut down);
    let k = 1.0 - ramp(0.25, 0.95, u) + 0.05 * (u * 14.0).sin() * arch(u);
    p.towards(&down, k.clamp(0.0, 1.0));
    p.stiff = 1.0;
}

// The Lobber.

/// Strolls along on springs, a thumb in the strap of its basket, the long arm swinging past its knees.
pub fn stroll(c: &Ctx, p: &mut Pose) {
    let w = c.walk;
    let a = w * TAU;
    let go = span(0.1, 1.2, c.speed);
    let spring = (a * 2.0 - 0.7).cos() * go;
    let feet = walking_feet(c, [w, w + 0.5], [0.56, 0.56], [0.19, 0.19], 0.11, 0.32);
    let idle = c.s(1.2, 0.0);
    stand(p, c, 0.05 + 0.035 * spring, v3(-0.03 + 0.03 * a.sin() * go, 0.0, 0.0));
    p.set(J::Pelvis, ry(-0.24 * a.cos() * go) * rz(0.06 * a.sin() * go));
    legs(c.rig, p, feet, 0.35);
    // Away from the weight on its shoulder.
    p.set(J::Torso, ry(0.20 * a.cos() * go) * rz(0.15 + 0.06 * (a - 0.4).sin() * go + 0.02 * idle) * rx(-0.06 + 0.05 * spring));
    // Its head goes forward and back like a hen's.
    track(p, c, rz(-0.10) * rx(0.12 * (a * 2.0 - 1.6).cos() * go), 0.8);
    let swing = (a + RIGHT as f32 * PI + PI).cos() * go;
    arm(p, RIGHT, 0.12 + 0.70 * swing, 0.20 + 0.03 * idle, 0.0, 0.14 + 0.25 * swing.max(0.0));
    hand(p, RIGHT, 0.25 - 0.35 * swing, 0.2);
    let chest = p.rot * p.get(J::Torso);
    reach(c.rig, p, LEFT, p.pos + chest * v3(0.17, 0.22, 0.25), chest * v3(1.0, -0.5, -0.2));
    lay_hand(p, LEFT, chest * v3(-0.5, 0.8, 0.1), chest * v3(-0.5, 0.0, -1.0));
    face(p, c, 0.22 + 0.12 * spring.max(0.0), [0.05, 0.30]);
}

/// As if there were a ball in it: hands together, knee up, the long arm goes right back, and it hangs there on one leg.
pub fn load_pitch(c: &Ctx, p: &mut Pose, u: f32) {
    let knee = ramp(0.0, 0.40, u);
    let back = ramp(0.22, 0.62, u);
    let go = ramp(0.86, 1.0, u);
    let hit = c.fighting_side();
    let s = out(hit);
    let teeter = (c.clock * 20.0).sin() * 0.03 * ramp(0.5, 0.8, u) * (1.0 - go);
    let held = knee * (1.0 - go);
    stand(p, c, 0.06 + 0.03 * back, v3(s * 0.09 * held + teeter * 0.5, 0.0, -0.10 * held + 0.14 * go));
    p.set(J::Pelvis, ry(s * 0.55 * held) * rx(-0.15 * held) * rz(s * 0.10 * held));
    let feet = [LEFT, RIGHT].map(|side| {
        if side == hit {
            foot(v3(out(side) * 0.10, 0.0, -0.06 * knee - 0.10 * go), 0.0, out(side) * 0.6 * knee)
        } else {
            foot(v3(out(side) * 0.10, 0.44 * held, 0.12 * held + 0.26 * go), 0.35 * held, out(side) * 0.1)
        }
    });
    legs(c.rig, p, feet, 0.2);
    p.set(
        J::Torso,
        ry(s * (0.35 * knee + 0.70 * back) - s * 0.45 * go) * rz(s * (0.10 * knee + 0.16 * back) + teeter) * rx(-0.30 * back + 0.32 * go),
    );
    track(p, c, rz(-s * 0.15 * back), 1.0);
    // Up and out behind: above the basket, where it is seen from the front as from above.
    arm(p, hit, lerp(1.0, 0.75, back), 0.10 + 1.75 * back, 0.25 * back, lerp(1.2, 0.12, back));
    hand(p, hit, 0.9 * back - 1.3 * go, 0.15);
    arm(p, 1 - hit, lerp(1.1, 1.55, back), 0.10, 0.0, lerp(1.2, 0.10, back));
    hand(p, 1 - hit, 0.3, 0.7 * back);
    p.stiff = 2.2;
    face(p, c, 0.15 + 0.55 * back, [-0.1, 0.35]);
}

// The Stitcher.

/// Bent double over its work as it goes: one hand holds it out at arm's length, to be seen through those glasses, and the other draws the thread right
/// across to the far side, as far as it will go, and comes back for more. Nobody else has their back as flat and their arms as wide.
pub fn sew_along(c: &Ctx, p: &mut Pose) {
    let w = c.walk;
    let a = w * TAU;
    let go = span(0.1, 1.2, c.speed);
    let feet = walking_feet(c, [w, w + 0.5], [0.58, 0.58], [0.09, 0.09], 0.20, 0.30);
    let roll = (a - 1.8).cos() * go;
    stand(p, c, 0.05 + 0.03 * go * (a * 2.0).cos(), v3(0.05 * roll, 0.0, 0.04));
    p.set(J::Pelvis, rz(-0.06 * roll) * ry(-0.16 * a.cos() * go));
    legs(c.rig, p, feet, 0.5);
    // Out slowly, back quickly.
    let t = (c.clock * 0.62 + c.seed).fract();
    let pull = if t < 0.62 { smooth(t / 0.62) } else { 1.0 - smooth((t - 0.62) / 0.38) };
    // On somebody else's legs it stands up straighter and holds its work low and far out, or nobody would see its own seam.
    let sewn = c.shape == Shape::Whole && c.legs != c.kind;
    let stoop = if sewn { 0.30 } else { 0.80 };
    p.set(J::Torso, ry(-0.30 * pull + 0.08 * a.cos() * go) * rz(-0.09 * roll + 0.10 * pull) * rx(stoop - 0.12 * pull));
    // Follows the needle, then looks up at whoever is there.
    track(p, c, ry(-0.25 * pull) * rx(0.10 - 0.25 * pull), 0.65);
    let chest = p.rot * p.get(J::Torso);
    let work = if sewn { v3(0.80, 0.30, 0.25) } else { v3(0.70, 0.85, 0.30) };
    let drawn = v3(-0.92, 0.74, 0.05);
    reach(c.rig, p, LEFT, p.pos + chest * work, chest * v3(1.0, -0.4, -0.3));
    lay_hand(p, LEFT, chest * v3(0.5, 0.7, 0.4), chest * v3(-0.8, 0.2, -0.4));
    let at = work.lerp(drawn, pull) + v3(-0.14 * (1.0 - pull), 0.06, 0.0) + Vec3::Y * 0.14 * arch(pull);
    reach(c.rig, p, RIGHT, p.pos + chest * at, chest * v3(-1.0, -0.6, -0.4));
    lay_hand(p, RIGHT, chest * v3(0.2 - 0.6 * pull, 0.9, 0.3), chest * v3(0.6, 0.0, -0.8));
    face(p, c, 0.12 + 0.25 * pull, [0.45 - 0.35 * pull, 0.30]);
}
