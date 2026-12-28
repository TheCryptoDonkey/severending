//! The following camera: high above and a little behind, slow to turn, and never in the way of a steady thumb.

use crate::math::*;
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// Down from the horizon.
const TILT: f32 = 60.0 * PI / 180.0;
pub const FOV: f32 = 41.0 * PI / 180.0;
const NEAR: f32 = 15.2;
/// Extra distance when the hero is crowded.
const EASE_OUT: f32 = 1.5;
/// Where a run begins: straight above the roofs, looking at the middle of the fair.
const HIGH: f32 = 44.0;
const STEEP: f32 = 78.0 * PI / 180.0;
const ABOVE: Vec3 = Vec3::new(0.0, 0.0, -2.0);
/// Extra distance once a night has been lasted.
const EASE_BACK: f32 = 3.2;
/// Fastest turn, radians a second.
const TURN: f32 = 1.75;
/// Running towards the camera: more than this far from the way it looks.
const TOWARDS: f32 = 2.15;
const AWAY: f32 = 1.85;
/// How long that must last before the camera does anything about it.
const PATIENCE: f32 = 0.8;

/// A turn in progress. The side is chosen once.
#[derive(Clone, Copy, Debug)]
struct Swing {
    side: f32,
    turned: f32,
    /// The hero's own change of heading since the swing began, and the last heading seen.
    veered: f32,
    heading: f32,
}

pub struct Rig {
    pub yaw: f32,
    omega: f32,
    focus: Vec2,
    lead: Vec2,
    dist: f32,
    height: f32,
    placed: bool,
    towards: f32,
    away: f32,
    swing: Option<Swing>,
    armed: bool,
    last_side: f32,
    trauma: f32,
    punch: f32,
    punch_v: f32,
    clock: f32,
    pub reduced_shake: bool,
    /// How far up it still is on its way down from above the roofs, 1 to 0.
    pub descent: f32,
    /// How far it has eased back at the end of a night, 0 to 1.
    pub ease: f32,
}

impl Default for Rig {
    fn default() -> Rig {
        Rig {
            yaw: PI,
            omega: 0.0,
            focus: Vec2::ZERO,
            lead: Vec2::ZERO,
            dist: NEAR,
            height: 0.0,
            placed: false,
            towards: 0.0,
            away: 0.0,
            swing: None,
            armed: true,
            last_side: 1.0,
            trauma: 0.0,
            punch: 0.0,
            punch_v: 0.0,
            clock: 0.0,
            reduced_shake: false,
            descent: 0.0,
            ease: 0.0,
        }
    }
}

/// What the camera follows.
#[derive(Clone, Copy)]
pub struct Subject {
    pub pos: Vec2,
    pub vel: Vec2,
    pub y: f32,
    /// How many threats are close, 0 to 1.
    pub crowd: f32,
    /// False while the hero is on the floor or being knocked about: no steering to read.
    pub steering: bool,
}

pub struct Limits {
    /// A stroke is being drawn: hold still.
    pub gesture: bool,
    pub reduced_motion: bool,
}

impl Rig {
    /// Start over behind the hero, looking north.
    pub fn reset(&mut self) {
        *self = Rig { clock: self.clock, reduced_shake: self.reduced_shake, descent: self.descent, ..Rig::default() };
    }
    /// A knock, 0 to 1.
    pub fn shake(&mut self, by: f32) {
        self.trauma = (self.trauma + by).min(1.0);
    }
    /// A quick lunge towards the action.
    pub fn kick(&mut self, by: f32) {
        self.punch_v -= by;
    }

    pub fn follow(&mut self, s: &Subject, limits: &Limits, dt: f32) -> sev_render::Camera {
        self.clock += dt;
        if !self.placed || self.focus.distance(s.pos) > 9.0 {
            self.placed = true;
            self.focus = s.pos;
            self.lead = Vec2::ZERO;
            self.height = 0.0;
        }
        self.turn(s, limits, dt);
        let lead = (s.vel * 0.24).clamp_length_max(1.7) * if limits.reduced_motion { 0.4 } else { 1.0 };
        self.lead = self.lead.lerp(lead, chase(2.4, dt));
        // Following is stiff: the hero stays put on the screen while the lead eases about.
        self.focus = self.focus.lerp(s.pos, chase(16.0, dt));
        self.height += (s.y * 0.35 - self.height) * chase(9.0, dt);
        let want = NEAR + EASE_OUT * s.crowd * if limits.reduced_motion { 0.5 } else { 1.0 };
        self.dist += (want - self.dist) * chase(0.9, dt);
        spring(&mut self.punch, &mut self.punch_v, 0.0, 24.0, 0.55, dt);
        self.trauma = (self.trauma - dt * 1.9).max(0.0);

        let at = self.focus + self.lead;
        let target = v3(at.x, 0.75 + self.height, at.y);
        // Neither changes the heading: steering reads it.
        let (up, ease) = if limits.reduced_motion { (0.0, 0.0) } else { (smooth(self.descent), smooth(self.ease)) };
        let target = target.lerp(ABOVE, up * 0.75);
        let dist = lerp(self.dist + EASE_BACK * ease, HIGH, up) + self.punch;
        self.frame(target, self.yaw, lerp(TILT, STEEP, up), dist, !limits.reduced_motion)
    }

    /// A camera looking at `target`. Shake moves both ends alike, so it never changes the heading.
    fn frame(&self, target: Vec3, yaw: f32, tilt: f32, dist: f32, moving: bool) -> sev_render::Camera {
        let back = -heading(yaw) * tilt.cos() + Vec3::Y * tilt.sin();
        let mut nudge = Vec3::ZERO;
        if self.trauma > 0.0 && moving && !self.reduced_shake {
            let k = self.trauma * self.trauma * 0.20;
            let c = self.clock;
            let right = v3(-yaw.cos(), 0.0, yaw.sin());
            nudge = right * ((c * 71.0).sin() + (c * 113.0).sin() * 0.5) * k + Vec3::Y * ((c * 83.0).cos() + (c * 131.0).sin() * 0.5) * k;
        }
        sev_render::Camera { eye: target + back * dist + nudge, target: target + nudge, fov_y: FOV }
    }

    fn turn(&mut self, s: &Subject, limits: &Limits, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if limits.reduced_motion {
            self.omega = 0.0;
            self.swing = None;
            return;
        }
        if limits.gesture {
            // Held for the stroke; whatever was going on resumes afterwards.
            if self.omega != 0.0 {
                self.omega *= (-40.0 * dt).exp();
                self.yaw = wrap(self.yaw + self.omega * dt);
            }
            return;
        }
        let running = s.vel.length() > 2.0 && s.steering;
        let to = s.vel.x.atan2(s.vel.y);
        let off = wrap(to - self.yaw);
        if running && off.abs() > TOWARDS {
            self.towards += dt;
            self.away = 0.0;
        } else {
            self.towards = (self.towards - dt * 3.0).max(0.0);
            if !running || off.abs() < AWAY {
                self.away += dt;
            }
        }
        if self.away > 0.15 {
            self.armed = true;
        }

        let mut goal = 0.0;
        match &mut self.swing {
            None => {
                if self.armed && self.towards > PATIENCE {
                    // The shorter way round; dead astern, the same way as last time.
                    let side = if off.abs() > PI - 0.25 { self.last_side } else { off.signum() };
                    self.last_side = side;
                    self.armed = false;
                    self.swing = Some(Swing { side, turned: 0.0, veered: 0.0, heading: to });
                }
            }
            Some(w) => {
                if running {
                    w.veered += wrap(to - w.heading);
                    w.heading = to;
                }
                // What is left to turn, on the side already chosen.
                let mut left = (off * w.side).rem_euclid(TAU);
                if left > PI * 1.5 {
                    left -= TAU;
                }
                // The hero is coming round with us: the thumb is steady and the ground is turning under it. Stop chasing.
                let dragged = w.turned > 0.30 && w.veered * w.side > w.turned * 0.55;
                let changed_mind = (w.veered * w.side < -1.0) || (w.veered.abs() > 1.2 && !dragged);
                if !running || left < 0.05 || dragged || changed_mind {
                    self.swing = None;
                    self.towards = 0.0;
                } else {
                    goal = w.side * TURN.min(left * 1.9 + 0.1);
                }
            }
        }
        self.omega += (goal - self.omega) * chase(if goal == 0.0 { 7.0 } else { 4.5 }, dt);
        if goal == 0.0 && self.omega.abs() < 1e-3 {
            self.omega = 0.0;
            return;
        }
        let by = self.omega * dt;
        if let Some(w) = &mut self.swing {
            w.turned += by * w.side;
        }
        self.yaw = wrap(self.yaw + by);
    }

    /// The front page: a slow drift round the fair at eye height for a giant.
    pub fn dolly(&mut self, dt: f32) -> sev_render::Camera {
        self.clock += dt;
        self.placed = false;
        let t = self.clock * 0.05;
        let yaw = PI + 0.55 * (t * 1.1).sin() + 0.12 * (t * 2.7).sin();
        let tilt = 0.47 + 0.07 * (t * 1.7).cos();
        let target = v3(2.0 * (t * 0.9).sin(), 1.1, -1.6 + 1.6 * (t * 1.3).cos());
        self.frame(target, yaw, tilt, 13.5 + 1.8 * (t * 0.8).cos(), false)
    }
}
