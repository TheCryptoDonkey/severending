//! One leg by itself. It hops, with a squash and a stretch, and falls over nothing. A Sprinter's also takes itself for a spear.

use crate::math::*;
use crate::pose::*;
use glam::Vec3;
use sev_sim::tune::{LEG_HOP_PERIOD, TRIP_ARC};
use sev_sim::{AttackKind, Mind, Parts, ZombieKind};
use std::f32::consts::{FRAC_PI_2, TAU};

/// The share of a hop it is in the air for, as the rules move it.
const AIR: f32 = 0.5;
/// Seconds until it lies there: fallen over by itself, and after a leap.
const TOPPLED: f32 = 0.36;
const OVER: f32 = 0.45;

pub fn side(parts: Parts) -> usize {
    if parts.any(Parts::LEG_L) {
        LEFT
    } else {
        RIGHT
    }
}

/// How far through a hop it is: off the ground at 0, down again at [`AIR`].
pub fn hop(clock: f32) -> f32 {
    (clock / LEG_HOP_PERIOD).rem_euclid(1.0)
}

/// Whether it left the floor, and whether it came down on it, between two moments of its clock.
pub fn beats(clock: [f32; 2]) -> (bool, bool) {
    let passed = |at: f32| {
        let [before, now] = clock.map(|c| (c / LEG_HOP_PERIOD - at).floor());
        before != now
    };
    (passed(0.0), passed(AIR))
}

/// When in a fall it meets the floor, and how heavily.
pub fn flop(mind: &Mind) -> Option<(f32, f32)> {
    match mind {
        Mind::Tripped { .. } => Some((TOPPLED, 0.6)),
        Mind::Recover { total, .. } if *total > 1.5 => Some((OVER, 1.0)),
        _ => None,
    }
}

/// A leg standing on the floor, and how it is then laid over.
#[derive(Clone, Copy)]
struct Hold {
    /// The hip, from the point under the ankle.
    hip: Vec3,
    /// The foot, toe down is positive.
    pitch: f32,
    /// A quarter turn lays it down with the hip in front, a quarter turn back with the foot in front.
    tip: f32,
    /// About its own length: which way the toes look once it lies.
    roll: f32,
}

fn hold(c: &Ctx, p: &mut Pose, k: Hold) {
    let s = side(c.parts);
    let [_, shin, foot] = leg_joints(s);
    let ankle = Vec3::Y * (c.rig.ankle + tip_lift(k.pitch, c.rig.ankle, c.rig.toe[s]));
    let bent = c.rig.leg[s].bend(k.hip, ankle, Vec3::X);
    let over = rx(k.tip) * ry(k.roll);
    p.rot = over * bent.first;
    // The middle of it stays where the rules have the piece.
    p.pos = over * k.hip - Vec3::Z * (k.tip.sin() * high(c) * 0.5);
    p.set(shin, bent.first.conjugate() * bent.second);
    p.set(foot, bent.second.conjugate() * rx(k.pitch));
    p.floor = Some(0.0);
}

/// Height of the hip of a straight leg.
fn high(c: &Ctx) -> f32 {
    c.rig.ankle + c.rig.leg[side(c.parts)].reach()
}

/// How far a trip slides it along: lying about its own middle its sole would stop well short of the ankles the rules let it catch.
/// As it lies there slanting, the sole gets a little less far than half its length.
fn slide(c: &Ctx) -> f32 {
    (TRIP_ARC.0 + 0.10 - high(c) * 0.5).max(0.0)
}

pub fn pose(c: &Ctx, p: &mut Pose) {
    let high = high(c);
    // Which side it comes to lie on. Never on its toes: from above it has to look like a leg.
    let lie = if c.seed > 0.5 { FRAC_PI_2 } else { -FRAC_PI_2 };
    let twitch = 0.16 * c.s(5.0, 0.0) * c.s(1.3, 1.0).max(0.0);
    let flat = Hold { hip: v3(0.0, high * 0.96, -0.05), pitch: 0.25 + twitch, tip: FRAC_PI_2, roll: lie };
    match c.mind {
        Mind::WindUp { attack: AttackKind::Hop, t, total } => {
            // Down to less than half of itself, a shiver, and up on its toes at the very last.
            let u = t / total;
            let down = ramp(0.0, 0.5, u);
            let go = ease_in(span(0.9, 1.0, u));
            let shiver = (c.clock * 58.0).sin() * 0.022 * ramp(0.45, 0.8, u) * (1.0 - go);
            let hip = v3(shiver, high * (lerp(0.96, 0.50, down) + 0.25 * go), lerp(-0.16 * down, 0.12, go));
            hold(c, p, Hold { hip, pitch: 0.5 * go, tip: 0.0, roll: 0.0 });
            p.scale = squash(1.0 - 0.18 * down + 0.16 * go);
            p.stiff = 2.0;
        }
        Mind::Strike { attack: AttackKind::Hop, t, total } => {
            // Sole first, as flat as it goes, with the shoe side on and its toes pulled back: end on it would pass for a fist.
            let u = t / total;
            hold(c, p, Hold { hip: v3(0.0, high, 0.0), pitch: -0.30, tip: -1.42, roll: lie });
            p.floor = Some(0.16 + 0.20 * arch(u));
            p.scale = v3(1.10, 0.95, 1.16);
            p.stiff = 5.0;
        }
        Mind::Recover { t, total } if total > 1.5 => {
            // The foot catches, the rest goes over it, and there it lies.
            let over = ease_out(span(0.0, OVER + 0.05, t));
            let up = ramp(total - 0.50, total - 0.05, t);
            let gone = Hold { tip: lerp(-1.42, FRAC_PI_2, over), ..flat };
            get_up(c, p, gone, up);
            p.floor = Some(0.16 * arch(span(0.0, OVER, t)) + 0.05 * arch(span(OVER, OVER + 0.2, t)));
        }
        Mind::WindUp { t, total, .. } => {
            // Draws its foot back and looks innocent.
            let u = t / total;
            let k = ramp(0.0, 0.55, u);
            let shiver = (c.clock * 50.0).sin() * 0.02 * ramp(0.5, 0.8, u);
            let hip = v3(shiver, high * lerp(0.96, 0.78, k), 0.10 * k);
            hold(c, p, Hold { hip, pitch: 0.75 * k, tip: 0.22 * k, roll: -lie * 0.35 * k });
            p.scale = squash(1.0 - 0.06 * k);
            p.stiff = 2.0;
        }
        Mind::Strike { t, total, .. } => {
            // The foot goes out from under it, at everybody's ankles.
            let k = ease_out(t / total * 1.2);
            hold(c, p, Hold { hip: v3(0.0, high, 0.0), pitch: -0.25, tip: lerp(0.1, -1.30, k), roll: lerp(-lie, lie, k) * 0.35 });
            // There at once: whoever it catches is caught as it sets off.
            p.pos.z += slide(c) * ease_out(t / total * 2.0);
            p.floor = Some(0.03);
            p.stiff = 4.0;
        }
        Mind::Recover { t, total } => {
            let u = t / total;
            let down = ramp(0.0, 0.25, u);
            let back = Hold { tip: lerp(-1.30, -FRAC_PI_2, down), roll: lerp(lie * 0.35, lie, down), ..flat };
            let up = ramp(0.5, 0.95, u);
            get_up(c, p, back, up);
            // And back to where the rules have had it all along.
            p.pos.z += slide(c) * (1.0 - up);
        }
        Mind::Tripped { t, .. } => {
            // Notices, topples, bounces once.
            let k = span(0.05, TOPPLED, t);
            let k = k * k;
            let tip = FRAC_PI_2 * k - 0.22 * arch(span(0.0, 0.16, t));
            hold(c, p, Hold { hip: flat.hip, pitch: flat.pitch * k, tip, roll: lie * ramp(0.10, TOPPLED, t) });
            p.floor = Some(0.07 * arch(span(TOPPLED, TOPPLED + 0.2, t)));
            p.scale = squash(1.0 - 0.14 * arch(span(0.33, 0.50, t)));
        }
        Mind::Tumble { .. } => hold(c, p, flat),
        _ => {
            let up = ramp(0.0, 0.45, c.awake);
            if up < 1.0 {
                get_up(c, p, flat, up);
            } else {
                hops(c, p, span(0.45, 0.75, c.awake));
            }
        }
    }
}

/// From lying to standing: it rocks up, a little too far, and has to catch itself.
fn get_up(c: &Ctx, p: &mut Pose, from: Hold, up: f32) {
    let high = high(c);
    let sway = arch(span(0.55, 1.0, up));
    let hip = from.hip.lerp(v3(0.07 * sway, high * (0.96 - 0.10 * sway), 0.0), up);
    let tip = from.tip * (1.0 - up) - from.tip.signum() * 0.20 * sway;
    hold(c, p, Hold { hip, pitch: from.pitch * (1.0 - up), tip, roll: from.roll * (1.0 - ramp(0.0, 0.7, up)) });
    p.scale = squash(1.0 + 0.08 * arch(up));
}

fn hops(c: &Ctx, p: &mut Pose, moving: f32) {
    let high = high(c);
    // The Shuffler's has no idea how this is done.
    let (clumsy, lift) = if c.kind == ZombieKind::Shuffler { (1.0, 0.15) } else { (0.35, 0.20) };
    let h = hop(c.clock);
    let air = (h * TAU).sin().max(0.0) * moving;
    let ready = (ramp(0.78, 1.0, h) + 1.0 - ramp(0.0, 0.10, h)) * moving;
    let since = h - AIR;
    let wobble = if since > 0.0 { (since * 34.0).sin() * (-since * 8.0).exp() } else { 0.0 } * moving;
    let thud = arch(span(AIR, AIR + 0.18, h)) * moving;
    let sway = 0.05 * c.s(TAU / LEG_HOP_PERIOD / 2.0, 0.0) * clumsy;
    let hip = v3(
        sway + 0.10 * wobble * clumsy,
        high * (0.96 - 0.16 * ready - 0.17 * thud + 0.04 * air),
        0.09 * air - 0.07 * ready + 0.07 * wobble * clumsy,
    );
    // Toes last off the floor, heel first back to it.
    let pitch = air * lerp(0.85, -0.45, (h / AIR).min(1.0));
    hold(c, p, Hold { hip, pitch, tip: 0.14 * air * clumsy, roll: 0.0 });
    p.floor = Some(lift * air);
    p.scale = squash(1.0 - 0.13 * ready - 0.16 * thud + 0.12 * air);
}
