//! The four places, parsed from `assets/*.json`: the one source of truth for layout, shared with the art scripts.

use crate::Place;
use glam::Vec2;
use serde::Deserialize;
use std::sync::OnceLock;

pub const ARENA_JSON: &str = include_str!("../assets/arena.json");
pub const BATH_JSON: &str = include_str!("../assets/bath.json");
pub const TRAIN_JSON: &str = include_str!("../assets/train.json");
pub const SNOW_JSON: &str = include_str!("../assets/snow.json");

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Bounds {
    pub min: Vec2,
    pub max: Vec2,
    pub corner_radius: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Block {
    pub id: String,
    pub kind: String,
    pub min: Vec2,
    pub max: Vec2,
    pub height: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Post {
    pub id: String,
    pub pos: Vec2,
    pub radius: f32,
}

/// Jump it, or bump into it.
#[derive(Clone, Debug, Deserialize)]
pub struct Barrier {
    pub id: String,
    pub min: Vec2,
    pub max: Vec2,
    pub height: f32,
}

/// A tall stall beside a gap. Its post is always solid. Cut down, it lies across `min..max`: big pieces cannot pass, small ones crawl
/// under, a samurai jumps it like a barrier.
#[derive(Clone, Debug, Deserialize)]
pub struct StallSpot {
    pub id: String,
    pub name: String,
    pub post: Vec2,
    pub radius: f32,
    pub min: Vec2,
    pub max: Vec2,
    pub height: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Lantern {
    pub pos: [f32; 3],
    pub radius: f32,
    pub intensity: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Spawn {
    pub id: String,
    pub pos: Vec2,
    pub facing: Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Z,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Passage {
    pub id: String,
    pub name: String,
    pub min: Vec2,
    pub max: Vec2,
    pub axis: Axis,
}

/// Water: the bathhouse's pool.
#[derive(Clone, Debug, Deserialize)]
pub struct Pool {
    pub id: String,
    pub min: Vec2,
    pub max: Vec2,
}

/// A trodden path through deep snow.
#[derive(Clone, Debug, Deserialize)]
pub struct Path {
    pub id: String,
    pub a: Vec2,
    pub b: Vec2,
    pub half_width: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Arena {
    pub name: String,
    pub bounds: Bounds,
    pub blocks: Vec<Block>,
    pub posts: Vec<Post>,
    pub barriers: Vec<Barrier>,
    /// At most [`crate::MAX_STALLS`].
    pub stalls: Vec<StallSpot>,
    pub lanterns: Vec<Lantern>,
    pub spawns: Vec<Spawn>,
    pub passages: Vec<Passage>,
    pub square: Rect,
    pub player_starts: Vec<Vec2>,
    pub bell: [f32; 3],
    #[serde(default)]
    pub pools: Vec<Pool>,
    #[serde(default)]
    pub paths: Vec<Path>,
}

/// What is solid at this moment: the arena, and the stalls lying across their gaps. Host and guest both build it from [`crate::World`].
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    pub arena: &'a Arena,
    /// Bit per stall that lies across its gap.
    pub fallen: u8,
    pub place: Place,
    /// Ticks of play so far, for whatever comes and goes by the clock.
    pub ticks: u32,
}

impl<'a> Ground<'a> {
    /// Every stall standing. For collision alone: it says nothing about where or when.
    pub fn clear(arena: &'a Arena) -> Ground<'a> {
        Ground { arena, fallen: 0, place: Place::Fair, ticks: 0 }
    }
    pub fn fallen_stalls(self) -> impl Iterator<Item = &'a StallSpot> {
        self.arena.stalls.iter().enumerate().filter(move |(i, _)| self.fallen >> i & 1 == 1).map(|(_, s)| s)
    }
}

impl Arena {
    pub fn fair() -> &'static Arena {
        Arena::of(Place::Fair)
    }

    pub fn of(place: Place) -> &'static Arena {
        static ALL: [OnceLock<Arena>; 4] = [const { OnceLock::new() }; 4];
        ALL[place.index()].get_or_init(|| {
            let json = [ARENA_JSON, BATH_JSON, TRAIN_JSON, SNOW_JSON][place.index()];
            serde_json::from_str(json).expect("the layouts are checked by a test")
        })
    }

    /// Whether a spot is on a trodden path: within its half width of the line from `a` to `b`, ends rounded. The art goes by the same rule.
    pub fn on_path(&self, at: Vec2) -> bool {
        self.paths.iter().any(|p| {
            let along = p.b - p.a;
            let k = ((at - p.a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
            at.distance_squared(p.a + along * k) <= p.half_width * p.half_width
        })
    }

    /// Beyond these distances from the centre a runner is on the outer loop.
    pub fn outer(&self) -> Vec2 {
        let half = (self.bounds.max - self.bounds.min) * 0.5;
        half - (half * 0.3).min(Vec2::splat(4.5))
    }

    /// The quiet scene's wanderer is called back once everybody is this far from it.
    pub fn wander_limit(&self) -> f32 {
        (self.bounds.max.x - self.bounds.min.x) * 0.375
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fairs_numbers_are_what_they_were() {
        assert_eq!(Arena::fair().outer(), Vec2::new(19.5, 12.5));
        assert_eq!(Arena::fair().wander_limit(), 18.0);
    }

    /// The two low walls are meant to be there: a samurai jumps them and stays on the path, zombies go round through the snow.
    #[test]
    fn the_paths_through_the_snow_are_clear() {
        let snow = Arena::of(Place::Snow);
        assert!(snow.player_starts.iter().chain(snow.spawns.iter().map(|s| &s.pos)).all(|&at| snow.on_path(at)));
        let mut in_the_way = Vec::new();
        for (x, y) in (-240..=240).flat_map(|x| (-180..=180).map(move |y| (x, y))) {
            let at = Vec2::new(x as f32, y as f32) * 0.1;
            if !snow.on_path(at) {
                continue;
            }
            let inside = |min: Vec2, max: Vec2| at.cmpgt(min).all() && at.cmplt(max).all();
            in_the_way.extend(snow.blocks.iter().filter(|b| inside(b.min, b.max)).map(|b| b.id.as_str()));
            in_the_way.extend(snow.barriers.iter().filter(|b| inside(b.min, b.max)).map(|b| b.id.as_str()));
            in_the_way.extend(snow.posts.iter().filter(|p| at.distance(p.pos) < p.radius).map(|p| p.id.as_str()));
        }
        in_the_way.sort();
        in_the_way.dedup();
        assert_eq!(in_the_way, ["bell_post", "snow_wall_e", "snow_wall_w"]);
        assert!(!Arena::fair().on_path(Vec2::ZERO), "no paths, no snow");
    }
}
