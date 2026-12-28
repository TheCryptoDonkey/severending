//! What stands out from what: samurai first, then whoever is about to strike, then whole zombies, then loose parts.
//! Every number that decides the order is here.

use crate::math::*;
use sev_sim::{PieceId, Shape, MAX_PLAYERS};

/// Each player's own light, for rings, outlines and ribbons.
pub const COLOURS: [[f32; 3]; MAX_PLAYERS] = [[1.0, 0.36, 0.14], [0.14, 0.90, 0.95], [1.0, 0.82, 0.16], [0.74, 0.52, 1.0]];

/// How much larger than the rules' own a samurai is drawn, about the feet.
pub const HERO_SCALE: f32 = 1.12;
/// Metres. The sword's is thinner: its brightness is its own.
pub const HERO_OUTLINE: f32 = 0.045;
pub const SWORD_OUTLINE: f32 = 0.022;
/// What is left of the colour of a zombie at a samurai's elbow that is not attacking.
pub const HUSH: [f32; 3] = [0.42, 0.42, 0.50];
/// Half the width of the chevron that says which way a samurai faces.
pub const FACING: f32 = 0.30;
/// Whoever is about to strike: thinner than a hero's, in the colour of the warning on the ground.
pub const MENACE_OUTLINE: f32 = 0.036;

/// The ring round the feet: close, thin and pale, where attacks are wide, filled and hot. Yours is a little stronger.
pub const RING_RADIUS: f32 = 0.82;
pub const RING_THICKNESS: [f32; 2] = [0.055, 0.080];
pub const RING_ALPHA: [f32; 2] = [0.50, 0.80];
pub const RING_PALE: f32 = 0.30;
/// The third seat's ring is two, this far apart; the fourth's is dots, so many and so big.
pub const RING_GAP: f32 = 0.15;
pub const RING_DOTS: usize = 16;
pub const RING_DOT: f32 = 0.095;
/// The second seat's ring is broken: so many dashes, each filling this much of its share.
pub const RING_DASHES: usize = 10;
pub const RING_DASH: f32 = 0.60;
/// The pool of light under a samurai: radius, how much of the floor it covers, how bright it is.
pub const POOL: (f32, f32, f32) = (1.9, 0.05, 3.0);
/// The floor round a samurai, darkened so that the samurai stands clear of it: radius and how much it takes.
pub const HOLLOW: (f32, f32) = (2.4, 0.55);
/// How much brighter than painted each seat is drawn: red is the darkest of the four in grey.
pub const LIFT: [f32; 4] = [1.45, 1.05, 1.0, 1.08];

/// Lime and violet, a step darker and greyer than they are painted. The models carry most of it.
pub const ZOMBIE_TINT: [f32; 3] = [0.98, 0.90, 0.98];
/// Anything that is not whole, or lies on its back, against a whole one on its feet: darker, and bluer, so that red gloves and shoes sink into
/// the night.
pub const LOOSE: [f32; 3] = [0.46, 0.52, 0.62];
/// Somebody with a blow on the way gets the colours back, and more.
pub const ATTACKER_TINT: [f32; 3] = [1.22, 1.18, 1.12];
/// How far one zombie may be from the next in tint and in size.
pub const VARIETY: f32 = 0.06;

/// A cut face: bright this long, then a dull rose.
pub const CAP_BRIGHT: f32 = 0.4;
pub const CAP_FRESH: [f32; 3] = [1.15, 1.10, 1.10];
pub const CAP_OLD: [f32; 3] = [0.40, 0.23, 0.28];

pub fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| lerp(a[i], b[i], k))
}
pub fn dim(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|x| x * k)
}

/// One zombie's own shade and size. All that is left of it keeps them.
pub fn variety(origin: PieceId) -> ([f32; 3], f32) {
    let r = |n: u32| (hash(origin.wrapping_mul(4).wrapping_add(n)) * 2.0 - 1.0) * VARIETY;
    let (shade, warm) = (1.0 + r(0), r(1));
    ([shade * (1.0 + warm), shade, shade * (1.0 - warm)], 1.0 + r(2))
}

/// How bright the thread at the waist is.
const THREAD: f32 = 1.35;

/// Heads and outfits there are of each kind.
pub const HEADS: usize = 3;
pub const OUTFITS: usize = 3;

/// Which head this zombie has, and which outfit. From its origin alone, so every phone agrees and it keeps them through cuts and joins.
pub fn head_of(origin: PieceId) -> usize {
    (hash(origin.wrapping_mul(4).wrapping_add(3)) * HEADS as f32) as usize % HEADS
}
pub fn outfit_of(origin: PieceId) -> usize {
    (hash(origin.wrapping_mul(0x2545_F491) ^ 0x0007_A11A) * OUTFITS as f32) as usize % OUTFITS
}

/// The tint of a body: `since` seconds since it was last cut, `down` 0 to 1 as it lies there, `menace` 0 to 1 as it makes up its mind to strike.
pub fn body_tint(shape: Shape, since: f32, down: f32, menace: f32) -> [f32; 3] {
    let quiet = if shape == Shape::Whole { down } else { ramp(0.10, CAP_BRIGHT, since) };
    let k = mix([1.0; 3], LOOSE, quiet);
    mix([0, 1, 2].map(|i| ZOMBIE_TINT[i] * k[i]), ATTACKER_TINT, menace)
}

pub fn cap_tint(since: f32) -> [f32; 3] {
    mix(CAP_FRESH, CAP_OLD, ramp(CAP_BRIGHT * 0.75, CAP_BRIGHT * 1.35, since))
}

/// The tint of the thread at the waist of a body of two kinds: it is what tells the two apart, so it stays bright whatever the body's own tint does.
pub fn thread_tint(body: [f32; 3]) -> [f32; 3] {
    mix(body, [THREAD; 3], 0.75)
}

/// The tint of an end face with a rag of trouser on it. The rag is painted so much stronger that under [`CAP_OLD`] it matches a loose leg that has
/// long been cut; this keeps it matching whatever the leg's own tint is at the moment.
pub fn rag_tint(body: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| CAP_OLD[i] * body[i] / (ZOMBIE_TINT[i] * LOOSE[i]))
}
