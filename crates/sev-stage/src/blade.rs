//! Where the blade is at any moment of a cut. The rules sweep an angle; this is the same angle, so what you see is what hits.
//! The ribbon behind the blade is drawn from the same function.

use crate::math::*;
use glam::{Quat, Vec3};
use sev_sim::tune::*;
use sev_sim::{Stance, Swing};
use std::f32::consts::TAU;

/// The sword relative to the samurai: `yaw` in the world, everything else about the body's axis.
#[derive(Clone, Copy, Debug)]
pub struct Blade {
    pub yaw: f32,
    pub pitch: f32,
    /// Height of the grip, and how far out from the axis it is held.
    pub height: f32,
    pub out: f32,
    /// Which way it is moving: +1 towards the samurai's left, and how steeply it climbs.
    pub way: f32,
    pub climb: f32,
}

impl Blade {
    pub fn dir(&self) -> Vec3 {
        aimed(self.yaw, self.pitch)
    }
    pub fn grip(&self) -> Vec3 {
        heading(self.yaw) * self.out + Vec3::Y * self.height
    }
    /// Along the blade with the edge leading.
    pub fn turn(&self) -> Quat {
        let across = v3(self.yaw.cos(), 0.0, -self.yaw.sin()) * self.way;
        look(self.dir(), -(across + Vec3::Y * self.climb))
    }
}

/// +1 for cuts that end on the samurai's left.
pub fn way_of(swing: Swing) -> f32 {
    if matches!(swing, Swing::Left | Swing::UpLeft | Swing::DownLeft) {
        1.0
    } else {
        -1.0
    }
}

/// -1 for a falling cut, 0 for a level one, 1 for a rising one.
pub fn rise_of(swing: Swing) -> f32 {
    match swing {
        Swing::Left | Swing::Right => 0.0,
        Swing::UpLeft | Swing::UpRight => 1.0,
        Swing::DownLeft | Swing::DownRight => -1.0,
    }
}

/// How far through the active window, 0 to 1 and clamped.
pub fn progress(stance: &Stance) -> Option<f32> {
    match *stance {
        Stance::Slash { t, .. } => Some(((t - SLASH_STARTUP) / SLASH_ACTIVE).clamp(0.0, 1.0)),
        Stance::Spin { t, .. } => Some(((t - SPIN_STARTUP) / SPIN_ACTIVE).clamp(0.0, 1.0)),
        _ => None,
    }
}

pub fn is_live(stance: &Stance) -> bool {
    match *stance {
        Stance::Slash { t, .. } => (SLASH_STARTUP..=SLASH_STARTUP + SLASH_ACTIVE).contains(&t),
        Stance::Spin { t, .. } => (SPIN_STARTUP..=SPIN_STARTUP + SPIN_ACTIVE).contains(&t),
        _ => false,
    }
}

/// The blade at a stance, with its clock moved by `ago` seconds into the past.
pub fn blade_at(stance: &Stance, ago: f32) -> Option<Blade> {
    match *stance {
        Stance::Slash { swing, t, centre } => Some(slash(swing, (t - ago).max(0.0), centre)),
        Stance::Spin { clockwise, t, start } => Some(spin(clockwise, (t - ago).max(0.0), start)),
        _ => None,
    }
}

fn slash(swing: Swing, t: f32, centre: f32) -> Blade {
    let way = way_of(swing);
    let rise = rise_of(swing);
    let from = centre - way * SLASH_ARC * 0.5;
    let u = ((t - SLASH_STARTUP) / SLASH_ACTIVE).clamp(0.0, 1.0);
    let after = ((t - SLASH_STARTUP - SLASH_ACTIVE) / SLASH_RECOVERY).clamp(0.0, 1.0);
    // Wound up a little past the start, and carried on well past the end.
    let wind = arch(t / SLASH_STARTUP) * f32::from(u8::from(t < SLASH_STARTUP));
    let follow = ease_out(after * 1.5);
    let yaw = from + way * (SLASH_ARC * u - 0.15 * wind + 0.95 * follow);
    let k = smooth(u);
    let (pitch, height) = if rise > 0.0 {
        (lerp(-0.27, 0.62, k), lerp(0.78, 1.30, k))
    } else if rise < 0.0 {
        (lerp(0.72, -0.26, k), lerp(1.42, 0.80, k))
    } else {
        (-0.045, 0.96)
    };
    let done = ramp(0.35, 1.0, after);
    let pitch = pitch + rise * 0.18 * follow;
    if way > 0.0 {
        // Finished on the wrong side for a right hand: up it goes, ready to come back over the shoulder.
        let up = Blade {
            yaw: lerp(yaw, centre - 0.2, done),
            pitch: lerp(pitch, 1.15, done),
            height: lerp(height, 1.05, done),
            out: lerp(0.36, 0.30, done),
            way,
            climb: 0.0,
        };
        return Blade { climb: rise * 0.9, ..up };
    }
    Blade { yaw, pitch: lerp(pitch, -0.12, done), height: lerp(height, 0.75, done), out: lerp(0.36, 0.33, done), way, climb: rise * 0.9 }
}

fn spin(clockwise: bool, t: f32, start: f32) -> Blade {
    let way = if clockwise { -1.0 } else { 1.0 };
    let u = ((t - SPIN_STARTUP) / SPIN_ACTIVE).clamp(0.0, 1.0);
    let after = ((t - SPIN_STARTUP - SPIN_ACTIVE) / SPIN_RECOVERY).clamp(0.0, 1.0);
    let wind = arch(t / SPIN_STARTUP) * f32::from(u8::from(t < SPIN_STARTUP));
    let skid = ease_out(after * 1.6);
    let done = ramp(0.55, 1.0, after);
    let yaw = start + way * (TAU * u - 0.45 * wind + 1.25 * skid);
    // Dips as the weight comes round, then the tip drops and drags the rest to a halt.
    let pitch = -0.03 + 0.07 * (u * TAU).sin() - 0.20 * skid;
    Blade {
        yaw: lerp(yaw, start + if clockwise { -1.6 } else { 0.3 }, done),
        pitch: lerp(pitch, if clockwise { -0.1 } else { 1.1 }, done),
        height: lerp(0.98 - 0.12 * skid, 1.0, done),
        out: 0.38,
        way,
        climb: 0.0,
    }
}
