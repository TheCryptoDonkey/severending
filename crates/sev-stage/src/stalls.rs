//! The stalls that can be cut down: they sway, topple across their gap, lie there being leant on, and are heaved up again.
//!
//! Everything follows [`World::stalls`], not the events: a guest may miss one.

use crate::cues::{Cues, Rumble};
use crate::fx::Fx;
use crate::math::*;
use glam::{Mat4, Quat, Vec2, Vec3};
use sev_audio::Sfx;
use sev_render::{Decal, DecalShape, Instance, MeshId, Model, Scene, Sprite, SpriteShape};
use sev_sim::arena::StallSpot;
use sev_sim::tune::{STALL_DOWN, STALL_FALL, STALL_REST, STALL_RISE};
use sev_sim::{Arena, Shape, Stall, World, MAX_STALLS};
use std::f32::consts::FRAC_PI_2;

/// How near its post the local samurai must be to be shown what a stall would close.
const HINT_RANGE: f32 = 5.0;
/// Heaves it takes to get one up again.
const HEAVES: f32 = 4.0;
/// Leaning on a fallen stall counts from this close.
const PRESS_RANGE: f32 = 0.75;

/// How a stall leaves the floor and gets back to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Up,
    Falling,
    Down,
    Rising,
}

fn kind_of(s: Stall) -> Kind {
    match s {
        Stall::Up { .. } => Kind::Up,
        Stall::Falling { .. } => Kind::Falling,
        Stall::Down { .. } => Kind::Down,
        Stall::Rising { .. } => Kind::Rising,
    }
}

/// The same stall `by` seconds later, for when the rules have stopped but it is still in the air.
pub fn later(s: Stall, by: f32) -> Stall {
    match s {
        Stall::Falling { t } if t + by >= STALL_FALL => Stall::Down { left: (STALL_DOWN - (t + by - STALL_FALL)).max(STALL_DOWN * 0.5) },
        Stall::Falling { t } => Stall::Falling { t: t + by },
        Stall::Rising { t } if t + by >= STALL_RISE => Stall::Up { rest: (STALL_REST - (t + by - STALL_RISE)).max(0.1) },
        Stall::Rising { t } => Stall::Rising { t: t + by },
        Stall::Down { left } => Stall::Down { left: (left - by).max(left * 0.5) },
        up => up,
    }
}

/// Along the ground from the post towards the gap: the long way of the gap, so that it lies square across.
pub fn toward(spot: &StallSpot) -> Vec2 {
    let size = spot.max - spot.min;
    let to = (spot.min + spot.max) * 0.5 - spot.post;
    if size.x > size.y {
        Vec2::new(to.x.signum(), 0.0)
    } else {
        Vec2::new(0.0, to.y.signum())
    }
}

/// How far a stall is tipped over, 0 upright to a quarter turn. `press` is how hard the crowd leans on it, 0 to 1.
pub fn tip(s: Stall, time: f32, seed: f32, press: f32) -> f32 {
    match s {
        Stall::Up { rest } => {
            // Just been stood up again: it takes a moment to stop rocking.
            let since = STALL_REST - rest;
            let rock = 0.09 * (-since * 2.6).exp() * (since * 9.0).sin();
            rock + 0.010 * (time * 1.1 + seed).sin() + 0.005 * (time * 2.7 + seed * 2.0).sin()
        }
        // Hangs for a moment, then goes all at once.
        Stall::Falling { t } => FRAC_PI_2 * span(0.0, STALL_FALL, t).powf(2.6),
        Stall::Down { left } => {
            let since = (STALL_DOWN - left).max(0.0);
            let bounce = 0.17 * (since * 13.0).sin().abs() * (-since * 6.5).exp();
            let shudder = 0.016 * press * ((time * 31.0 + seed).sin() * (time * 11.0).sin()).abs();
            FRAC_PI_2 - bounce - shudder
        }
        // Up a bit, back a little, up a bit more.
        Stall::Rising { t } => {
            let u = span(0.0, STALL_RISE, t) * HEAVES;
            let (n, k) = (u.floor(), u.fract());
            let heave = if u >= HEAVES { HEAVES } else { n + (ramp(0.10, 0.62, k) * 1.16 - ramp(0.66, 1.0, k) * 0.16) };
            FRAC_PI_2 * (1.0 - heave / HEAVES)
        }
    }
}

/// Turns a stall by `tip` about the foot of its post.
pub fn turn(way: Vec2, tip: f32) -> Quat {
    Quat::from_axis_angle(Vec3::Y.cross(flat(way)), tip)
}

struct Prop {
    parts: Vec<(MeshId, Vec3)>,
    pivot: Vec3,
}

#[derive(Clone, Copy, Default)]
struct Shown {
    was: Option<Kind>,
    press: f32,
    heaves: u32,
    hint: f32,
    /// Seconds until the next glint.
    glint: f32,
}

pub struct Stalls {
    props: [Option<Prop>; MAX_STALLS],
    shown: [Shown; MAX_STALLS],
}

/// A jolt for the camera and the hand, from something heavy.
pub struct Jolt {
    pub shake: f32,
    pub rumble: Rumble,
}

fn prop(model: &Model, name: &str) -> Option<Prop> {
    let root = model.find(name)?;
    let mut at = vec![Vec3::ZERO; model.nodes.len()];
    let mut mine = vec![false; model.nodes.len()];
    let mut parts = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        at[i] = n.parent.map_or(Vec3::ZERO, |p| at[p]) + n.offset;
        mine[i] = i == root || n.parent.is_some_and(|p| mine[p]);
        if let (true, Some(mesh)) = (mine[i], n.mesh) {
            parts.push((mesh, at[i] - at[root]));
        }
    }
    (!parts.is_empty()).then(|| Prop { parts, pivot: at[root] })
}

impl Stalls {
    pub fn new(arena: &Model) -> Stalls {
        // Only the fair has stalls to cut; its props are the ones to look for.
        let spots = &Arena::fair().stalls;
        Stalls {
            props: std::array::from_fn(|i| spots.get(i).and_then(|s| prop(arena, &format!("stall_{}", s.id)))),
            shown: Default::default(),
        }
    }
    pub fn clear(&mut self) {
        self.shown = Default::default();
    }

    /// `past` is how long the rules have been standing still at the end of a run. Without a local samurai (`me`) nothing is hinted at.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        world: &World,
        me: Option<usize>,
        past: f32,
        time: f32,
        dt: f32,
        scene: &mut Scene,
        fx: &mut Fx,
        cues: &mut Cues,
    ) -> Option<Jolt> {
        let hero = me.and_then(|m| world.players.get(m));
        let mut jolt = None;
        for (i, spot) in Arena::of(world.place).stalls.iter().enumerate().take(MAX_STALLS) {
            let stall = later(world.stalls[i], past);
            let shown = &mut self.shown[i];
            let kind = kind_of(stall);
            let way = toward(spot);
            let (long, seed) = (span_of(spot, way), i as f32 * 1.9);
            let post = flat(spot.post);
            let mid = flat((spot.min + spot.max) * 0.5);
            let far = hero.map_or(9.0, |s| flat(s.pos).distance(mid));

            let changed = shown.was.is_some_and(|w| w != kind);
            shown.was = Some(kind);
            if changed && dt > 0.0 {
                match kind {
                    Kind::Falling => {
                        cues.play(Sfx::StallCrack, 1.0, post, 1.0);
                        for _ in 0..4 {
                            fx.sparks(post + Vec3::Y * 0.9);
                        }
                        fx.puff(post, 0.5, Vec3::ZERO);
                    }
                    Kind::Down => {
                        cues.play(Sfx::StallCrash, 1.0, mid, 1.0);
                        for k in 0..7 {
                            let out = (k as f32 + 0.5) / 7.0 * long;
                            fx.puff(post + flat(way) * out, 0.8, Vec3::ZERO);
                        }
                        let near = 1.0 - span(5.0, 16.0, far);
                        let rumble = if near > 0.5 { Rumble::Medium } else { Rumble::Light };
                        jolt = (near > 0.0).then_some(Jolt { shake: 0.75 * near, rumble });
                    }
                    Kind::Rising => shown.heaves = 0,
                    Kind::Up => fx.puff(post, 0.5, Vec3::ZERO),
                }
            }
            if let Stall::Rising { t } = stall {
                let n = 1 + (span(0.0, STALL_RISE, t) * HEAVES) as u32;
                if n > shown.heaves && n as f32 <= HEAVES && dt > 0.0 {
                    if shown.heaves == 0 {
                        cues.play(Sfx::StallHeave, 0.9, mid, 1.0);
                    }
                    shown.heaves = n;
                    fx.puff(post + flat(way) * long * 0.8, 0.3, Vec3::ZERO);
                }
            }

            // Everybody too big to crawl under who has walked up against it.
            let leaning = if kind == Kind::Down && past <= 0.0 {
                let near = |p: &&sev_sim::Piece| {
                    matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs)
                        && p.pos.distance(p.pos.clamp(spot.min, spot.max)) < PRESS_RANGE
                };
                (world.pieces.iter().filter(near).count() as f32 / 3.0).min(1.0)
            } else {
                0.0
            };
            shown.press += (leaning - shown.press) * chase(5.0, dt);

            let ready = matches!(stall, Stall::Up { rest } if rest <= 0.0) && past <= 0.0;
            if let Some(prop) = &self.props[i] {
                let angle = tip(stall, time, seed, shown.press);
                let base = Mat4::from_rotation_translation(turn(way, angle), prop.pivot);
                let opacity = 1.0 - 0.6 * hero.map_or(0.0, |s| hides(prop.pivot, angle, flat(s.pos) + Vec3::Y * 0.9, scene.camera.eye));
                for &(mesh, offset) in &prop.parts {
                    let mut it = Instance::new(mesh, base * Mat4::from_translation(offset));
                    it.opacity = opacity;
                    scene.instances.push(it);
                }
                shown.glint -= dt;
                if shown.glint <= 0.0 {
                    shown.glint = 2.6;
                }
                // A star that opens and shuts where the cut would go.
                let k = arch(span(0.0, 0.42, 2.6 - shown.glint));
                if ready && k > 0.0 {
                    let toward_eye = (scene.camera.eye - prop.pivot).with_y(0.0).normalize_or_zero();
                    let mut star = |size: f32, shape, alpha| {
                        scene.sprites.push(Sprite {
                            shape,
                            pos: prop.pivot + Vec3::Y * 1.15 + toward_eye * (spot.radius + 0.10),
                            size: size * k,
                            rot: 0.5 + k * 0.6,
                            color: [1.0, 0.95, 0.78, alpha],
                            additive: true,
                        })
                    };
                    star(0.42, SpriteShape::Star, 0.85);
                    star(0.9, SpriteShape::Glow, 0.35);
                }
            }

            // What it would close: a pale line on the floor, thin where attacks are thick and hot.
            let near = hero.is_some_and(|s| s.pos.distance(spot.post) < HINT_RANGE);
            shown.hint += (f32::from(u8::from(ready && near)) - shown.hint) * chase(9.0, dt);
            if shown.hint > 0.02 && hero.is_some() {
                outline(spot, 0.42 * shown.hint, &mut scene.decals);
            }
        }
        jolt
    }
}

/// From the post to the far end of the gap.
fn span_of(spot: &StallSpot, way: Vec2) -> f32 {
    let far = if way.x + way.y > 0.0 { spot.max } else { spot.min };
    (far - spot.post).dot(way).abs()
}

fn outline(spot: &StallSpot, alpha: f32, out: &mut Vec<Decal>) {
    const HALF: f32 = 0.03;
    let (a, b) = (spot.min, spot.max);
    let size = b - a;
    let mut line = |from: Vec2, yaw: f32, length: f32| {
        out.push(Decal {
            shape: DecalShape::Lane,
            pos: flat(from),
            yaw,
            size: Vec2::new(HALF, length),
            color: [0.72, 0.74, 0.95, alpha],
            fill: 0.0,
            dashed: false,
        });
    };
    line(a, FRAC_PI_2, size.x);
    line(Vec2::new(a.x, b.y), FRAC_PI_2, size.x);
    line(a, 0.0, size.y);
    line(Vec2::new(b.x, a.y), 0.0, size.y);
}

/// How much a standing stall is between the camera and the hero.
fn hides(post: Vec3, tip: f32, hero: Vec3, eye: Vec3) -> f32 {
    let to = eye - hero;
    let flat_to = Vec2::new(to.x, to.z);
    let d = Vec2::new(post.x - hero.x, post.z - hero.z);
    let along = (d.dot(flat_to) / flat_to.length_squared().max(1e-3)).clamp(0.0, 1.0);
    let aside = (d - flat_to * along).length();
    let height = hero.y + to.y * along;
    (1.0 - span(0.5, 1.2, aside)) * (1.0 - span(3.2, 4.6, height)) * span(0.0, 0.05, along) * (1.0 - span(0.2, 0.9, tip))
}
