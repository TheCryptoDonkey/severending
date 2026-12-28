//! The bathhouse's own: its steam, the rings where something lands, and the wet a roll leaves behind.

use crate::cues::Cues;
use crate::math::*;
use glam::{Vec2, Vec3};
use sev_audio::Sfx;
use sev_render::{Decal, DecalShape, Scene, Sprite, SpriteShape};
use sev_sim::{Arena, Mind, PieceId, Place, Samurai, Shape, Stance, World};

/// Soft cards rolling over each quarter of the ring, the first few along its two open edges. Far enough apart, across the
/// quarters too, that no two ever lie over each other.
const CARDS: [Vec2; 6] =
    [Vec2::new(2.6, 8.4), Vec2::new(12.0, 2.7), Vec2::new(19.2, 2.7), Vec2::new(9.6, 7.4), Vec2::new(16.4, 7.6), Vec2::new(5.4, 13.6)];
const CARD_SIZE: f32 = 2.6;
/// How far a card drifts from its place, each way.
const SWAY: f32 = 0.6;
const RIPPLE: f32 = 0.8;
const TRAIL: f32 = 1.3;
/// Seconds it takes to climb out of the pool, at the end of the time away.
const CLIMB: f32 = 0.6;

#[derive(Default)]
pub struct Bath {
    /// Where, and how old.
    ripples: Vec<(Vec2, f32)>,
    /// Where, and how old.
    wet: Vec<(Vec2, f32)>,
    rolled: [Option<Vec2>; sev_sim::MAX_PLAYERS],
    afloat: f32,
    /// Who is in the water, and which quarters had steam, at the last look.
    swimmers: Vec<(PieceId, bool)>,
    steaming: [bool; 4],
}

impl Bath {
    /// Something has come down on the floor or in the water.
    pub fn splash(&mut self, at: Vec3) {
        if self.ripples.len() < 24 {
            self.ripples.push((Vec2::new(at.x, at.z), 0.0));
        }
    }

    pub fn show(&mut self, world: &World, time: f32, dt: f32, scene: &mut Scene, cues: &mut Cues) {
        if world.place != Place::Bath {
            *self = Bath::default();
            return;
        }
        let steam = sev_sim::place::steam(world.score.ticks);
        scene.air.bath = true;
        scene.air.steam = steam;
        // North-west, north-east, south-east, south-west.
        let corner = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let arena = Arena::of(Place::Bath);
        for (q, (&thick, (x, z))) in steam.iter().zip(corner).enumerate() {
            // A quarter that starts to fill hisses, from its nearest spot.
            if thick > 0.0 && !self.steaming[q] {
                let ear = scene.focus;
                let near = v3(x * (ear.x * x).clamp(2.0, 18.0), 0.0, z * (ear.z * z).clamp(2.0, 13.0));
                cues.play(Sfx::SteamHiss, 0.9, near, 1.0);
            }
            self.steaming[q] = thick > 0.0;
            if thick < 0.02 {
                continue;
            }
            for (n, card) in CARDS.iter().enumerate() {
                let turn = time * 0.21 + (q * CARDS.len() + n) as f32 * 2.4;
                let at = *card * Vec2::new(x, z) + Vec2::new(turn.sin(), (turn * 0.8).cos()) * SWAY;
                // Warm where a lantern hangs over it.
                let lamp =
                    arena.lanterns.iter().map(|l| 1.0 - span(1.0, 6.0, Vec2::new(l.pos[0], l.pos[2]).distance(at))).fold(0.0, f32::max);
                let color = [lerp(0.20, 0.72, lamp), lerp(0.50, 0.52, lamp), lerp(0.55, 0.32, lamp)];
                scene.sprites.push(Sprite {
                    shape: SpriteShape::Glow,
                    pos: v3(at.x, 0.8 + 0.3 * (turn * 1.7).sin(), at.y),
                    size: CARD_SIZE,
                    rot: 0.0,
                    color: [color[0], color[1], color[2], 0.24 * thick],
                    additive: false,
                });
            }
        }

        // Going in splashes, getting out drips.
        let wet = |p: Vec2| arena.pools.iter().any(|w| p.cmpge(w.min).all() && p.cmple(w.max).all());
        let mut swimmers = Vec::new();
        for p in &world.pieces {
            let Mind::Away { t, total } = p.mind else { continue };
            if !wet(p.pos) {
                continue;
            }
            let climbing = total - t <= CLIMB;
            match self.swimmers.iter().find(|s| s.0 == p.id) {
                None => {
                    let big = matches!(p.shape, Shape::Whole | Shape::Upper | Shape::Legs);
                    cues.play(if big { Sfx::SplashBig } else { Sfx::SplashSmall }, 0.9, flat(p.pos), 1.0);
                }
                Some(&(_, false)) if climbing => cues.play(Sfx::ClimbOut, 0.8, flat(p.pos), 1.0),
                Some(_) => {}
            }
            swimmers.push((p.id, climbing));
        }
        self.swimmers = swimmers;

        // Whatever floats keeps stirring the water.
        self.afloat -= dt;
        if self.afloat <= 0.0 {
            self.afloat = 0.3;
            for p in &world.pieces {
                if matches!(p.mind, Mind::Away { .. }) && wet(p.pos) {
                    self.splash(flat(p.pos));
                }
            }
        }
        for (k, s) in world.players.iter().enumerate().take(sev_sim::MAX_PLAYERS) {
            self.trail(k, s);
        }

        for r in &mut self.ripples {
            r.1 += dt;
        }
        self.ripples.retain(|r| r.1 < RIPPLE);
        for &(at, age) in &self.ripples {
            let u = age / RIPPLE;
            scene.decals.push(Decal {
                shape: DecalShape::Ring { thickness: 0.05 },
                pos: flat(at),
                yaw: 0.0,
                size: Vec2::splat(lerp(0.2, 1.3, ease_out(u))),
                color: [0.66, 0.94, 0.96, 0.34 * (1.0 - u)],
                fill: 1.0,
                dashed: false,
            });
        }
        for w in &mut self.wet {
            w.1 += dt;
        }
        self.wet.retain(|w| w.1 < TRAIL);
        // Soft pale patches running into each other: nothing with an edge, which would read as an attack.
        for &(at, age) in &self.wet {
            scene.decals.push(Decal {
                shape: DecalShape::Blob,
                pos: flat(at),
                yaw: 0.0,
                size: Vec2::splat(0.5),
                color: [0.56, 0.84, 0.90, 0.17 * (1.0 - age / TRAIL)],
                fill: 0.0,
                dashed: false,
            });
        }
    }

    /// A stretch of wet for every bit of ground rolled and slid over.
    fn trail(&mut self, k: usize, s: &Samurai) {
        if !matches!(s.stance, Stance::Roll { .. }) {
            self.rolled[k] = None;
            return;
        }
        let from = *self.rolled[k].get_or_insert(s.pos);
        let gone = from.distance(s.pos);
        if gone > 0.25 {
            if gone < 2.0 && self.wet.len() < 60 {
                self.wet.push((s.pos, 0.0));
            }
            self.rolled[k] = Some(s.pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_cards_of_steam_ever_lie_over_each_other() {
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let all: Vec<Vec2> = corners.iter().flat_map(|&(x, z)| CARDS.map(|c| c * Vec2::new(x, z))).collect();
        assert!(all.len() <= 24);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                // Both drifting straight at each other.
                assert!(a.distance(*b) - 2.0 * SWAY * std::f32::consts::SQRT_2 >= CARD_SIZE, "{a} {b}");
            }
        }
    }
}
