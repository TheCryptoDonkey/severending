//! What the blade does: the angular sweep, the seam table and what flies where.

use crate::geom::{dir, left, way_out, wrap, yaw_of};
use crate::stalls::is_big;
use crate::tune::*;
use crate::types::*;
use crate::way::charge_path;
use crate::{Extra, Ground, Sim};
use glam::Vec2;
use std::f32::consts::TAU;

/// The shape that a parts mask makes. The only place shapes are derived.
pub fn shape_of(parts: Parts) -> Shape {
    let parts = parts.tidy();
    if parts.has(Parts::HEAD_TORSO) {
        if parts.has(Parts::LEGS) {
            Shape::Whole
        } else {
            Shape::Upper
        }
    } else if parts.has(Parts::LEGS) {
        Shape::Legs
    } else if parts.any(Parts::LEG_L.with(Parts::LEG_R)) {
        Shape::Leg
    } else if parts.any(Parts::ARM_L.with(Parts::ARM_R)) {
        if parts.any(Parts::PALM_L.with(Parts::PALM_R)) {
            Shape::Arm
        } else {
            Shape::Sleeve
        }
    } else if parts.any(Parts::PALM_L.with(Parts::PALM_R)) {
        if parts.any(Parts::FINGERS_L.with(Parts::FINGERS_R)) {
            Shape::Hand
        } else {
            Shape::Palm
        }
    } else {
        Shape::Fingers
    }
}

/// Ground radius of a piece, for collision, separation and the blade.
pub fn radius_of(shape: Shape) -> f32 {
    match shape {
        Shape::Whole | Shape::Upper => RADIUS_BODY,
        Shape::Legs => RADIUS_LEGS,
        Shape::Leg => RADIUS_LEG,
        Shape::Arm => RADIUS_ARM,
        Shape::Sleeve => RADIUS_SLEEVE,
        Shape::Hand => RADIUS_HAND,
        Shape::Palm | Shape::Fingers => RADIUS_SMALL,
    }
}

fn arm(side: Side) -> Parts {
    match side {
        Side::Left => Parts::ARM_L,
        Side::Right => Parts::ARM_R,
    }
}

/// Everything that leaves with a shoulder.
fn whole_arm(side: Side) -> Parts {
    match side {
        Side::Left => Parts::ARM_L.with(Parts::PALM_L).with(Parts::FINGERS_L),
        Side::Right => Parts::ARM_R.with(Parts::PALM_R).with(Parts::FINGERS_R),
    }
}

/// The side an arm or hand piece came from.
fn side_of(parts: Parts) -> Side {
    if parts.any(whole_arm(Side::Left)) {
        Side::Left
    } else {
        Side::Right
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    /// Split at `seam`; `loose` is the mask that leaves. `trip` trips the remaining body.
    Cut {
        seam: Seam,
        loose: Parts,
        trip: bool,
    },
    Bat {
        high: bool,
        strong: bool,
    },
}

/// The seam table. `swing` is `None` for a spin. `axis` is the direction the blade is travelling across the target.
pub fn choose_seam(_kind: ZombieKind, parts: Parts, swing: Option<Swing>, pos: Vec2, yaw: f32, axis: Vec2) -> Outcome {
    #[derive(PartialEq)]
    enum Cutting {
        Flat,
        Up,
        Down,
    }
    let way = match swing {
        None | Some(Swing::Left | Swing::Right) => Cutting::Flat,
        Some(Swing::UpLeft | Swing::UpRight) => Cutting::Up,
        Some(Swing::DownLeft | Swing::DownRight) => Cutting::Down,
    };
    let shape = shape_of(parts);
    // Which shoulder the blade reaches first, decided from where the shoulders really are.
    let l = pos + left(yaw) * SHOULDER_OFFSET;
    let r = pos - left(yaw) * SHOULDER_OFFSET;
    let first = if l.dot(axis) <= r.dot(axis) { Side::Left } else { Side::Right };
    let last = if first == Side::Left { Side::Right } else { Side::Left };
    let shoulder = |prefer: Side, other: Side| {
        [prefer, other].into_iter().find(|&s| parts.has(arm(s))).map(|s| Outcome::Cut {
            seam: Seam::Shoulder(s),
            loose: Parts(parts.0 & whole_arm(s).0),
            trip: way == Cutting::Down && shape == Shape::Whole,
        })
    };
    let waist = Outcome::Cut { seam: Seam::Waist, loose: Parts::LEGS, trip: false };
    let bat = Outcome::Bat { high: way == Cutting::Up, strong: way == Cutting::Down };
    match shape {
        Shape::Whole => match way {
            Cutting::Flat => waist,
            Cutting::Up => shoulder(last, first).unwrap_or(waist),
            Cutting::Down => shoulder(first, last).unwrap_or(waist),
        },
        Shape::Upper => match way {
            Cutting::Flat | Cutting::Down => shoulder(first, last).unwrap_or(bat),
            Cutting::Up => shoulder(last, first).unwrap_or(bat),
        },
        Shape::Arm if way != Cutting::Up => {
            let s = side_of(parts);
            let hand = whole_arm(s).without(arm(s));
            Outcome::Cut { seam: Seam::Wrist(s), loose: Parts(parts.0 & hand.0), trip: false }
        }
        Shape::Legs if way != Cutting::Up => Outcome::Cut { seam: Seam::Hips, loose: Parts::LEG_R, trip: false },
        // A hand is one piece for good, palm and fingers.
        _ => bat,
    }
}

/// Seam height in world space, for the flash and the debris.
fn seam_height(seam: Seam, parts: Parts) -> f32 {
    let shape = shape_of(parts);
    match seam {
        Seam::Waist => 0.85,
        Seam::Hips => 0.7,
        Seam::Shoulder(_) => {
            if shape == Shape::Whole {
                1.3
            } else {
                0.55
            }
        }
        Seam::Wrist(_) | Seam::Fingers(_) => 0.15,
    }
}

impl Sim {
    /// Runs the blade for every samurai who is mid-swing.
    pub(crate) fn sweep(&mut self) {
        for player in 0..self.world.players.len() {
            let s = &self.world.players[player];
            if !s.connected {
                continue;
            }
            // `t` is zero on the tick a swing starts: give it an id and a clean hit list.
            let (t, startup, active) = match s.stance {
                Stance::Slash { t, .. } => (t, SLASH_STARTUP, SLASH_ACTIVE),
                Stance::Spin { t, .. } => (t, SPIN_STARTUP, SPIN_ACTIVE),
                _ => continue,
            };
            if t == 0.0 {
                self.swing_counter += 1;
                self.swings[player].id = self.swing_counter;
                self.swings[player].hit.clear();
                self.swings[player].landed = false;
                continue;
            }
            if t <= startup || t - DT >= startup + active {
                continue;
            }
            let prev = ((t - DT - startup) / active).clamp(0.0, 1.0);
            let cur = ((t - startup) / active).clamp(0.0, 1.0);
            self.sweep_slice(player, prev, cur);
            if cur >= 1.0 && !self.swings[player].landed {
                self.events.push(Event::Whiff { player: player as u8 });
                self.swings[player].landed = true;
            }
        }
    }

    fn sweep_slice(&mut self, player: usize, prev: f32, cur: f32) {
        let s = &self.world.players[player];
        let origin = s.pos;
        // `from` is the yaw where the blade starts, `way` the sign it turns in.
        let (from, way, arc, reach, swing, centre) = match s.stance {
            Stance::Slash { swing, centre, .. } => {
                let way = if matches!(swing, Swing::Left | Swing::UpLeft | Swing::DownLeft) { 1.0 } else { -1.0 };
                (centre - way * SLASH_ARC * 0.5, way, SLASH_ARC, SLASH_REACH, Some(swing), centre)
            }
            Stance::Spin { clockwise, start, .. } => (start, if clockwise { -1.0 } else { 1.0 }, TAU, SPIN_REACH, None, start),
            _ => return,
        };
        // How far round the blade meets a circle, if it does within this slice.
        let meets = |d: Vec2, r: f32| {
            let dist = d.length();
            if dist > reach + r * 0.5 {
                return None;
            }
            let width = if dist > r { (r / dist).asin() } else { 1.6 };
            // Angle travelled by the blade before reaching the target.
            let mut at = (way * wrap_from(yaw_of(d), from)).rem_euclid(TAU);
            if at > arc + width && at - TAU >= -width {
                at -= TAU;
            }
            if at < -width || at > arc + width {
                return None;
            }
            let key = at.clamp(0.0, arc);
            (key <= cur * arc && at + width >= prev * arc).then_some(key)
        };
        for (i, spot) in self.arena.stalls.iter().enumerate() {
            if self.world.stalls[i] == Stall::default() && meets(spot.post - origin, spot.radius).is_some() {
                self.cut_stall(player, i);
            }
        }
        let id = self.swings[player].id;
        let mut candidates = std::mem::take(&mut self.candidates);
        candidates.clear();
        for (i, p) in self.world.pieces.iter().enumerate() {
            if p.born_swing == id || matches!(p.mind, Mind::Arrive { .. }) || crate::mind::out_of_it(p) || p.y > 2.5 {
                continue;
            }
            if self.swings[player].hit.contains(&p.id) {
                continue;
            }
            if let Some(key) = meets(p.pos - origin, radius_of(p.shape)) {
                candidates.push((key, i));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for &(_, i) in &candidates {
            self.strike_piece(player, i, swing, way, centre);
        }
        self.candidates = candidates;
    }

    /// What no blade can cut is knocked clear of the ground it lay on, and stays down for a while. Where a wall is in the way it goes the nearest
    /// way past that. Whoever is partly under a stall that has just come down flies from where the shortest way out of it ends, and gets there as it
    /// goes: never through it. And rather not to where another samurai stands. Returns the way it goes.
    pub(crate) fn knock(&mut self, i: usize, from: Vec2, throw: Vec2, high: bool, strong: bool) -> Vec2 {
        let (ground, standing) = (self.ground(), self.standing());
        let p = &mut self.world.pieces[i];
        let far = KNOCK_AWAY * if strong { STRONG_BAT } else { 1.0 };
        // What is small goes under a stall that has come down, as ever.
        let ground = if is_big(p.shape) { ground } else { Ground { fallen: 0, ..ground } };
        let start = p.pos + way_out(ground, p.pos, radius_of(p.shape)).unwrap_or_default();
        let end = |k: i32| {
            // Straight on, then a little to one side, to the other, further to the one, and so on.
            let turn = (k + 1) / 2 * if k % 2 == 0 { 1 } else { -1 };
            let way = charge_path(ground, start, yaw_of(throw) + turn as f32 * TAU / KNOCK_WAYS as f32, far, radius_of(p.shape));
            way.points()[1]
        };
        // Far from where it lay and far from whoever struck.
        let off = |at: &Vec2| at.distance(start).min(at.distance(from));
        let ends = || (0..KNOCK_WAYS).map(end);
        let friends = || standing.iter().filter(|s| s.distance(from) > 1e-3);
        // Slowing down in steps of a tick it stops a twentieth short.
        let clear = |at: &Vec2| friends().all(|s| [*at, start.lerp(*at, 0.95)].iter().all(|at| s.distance(*at) >= KNOCK_CLEAR));
        let furthest = |a: &Vec2, b: &Vec2| off(a).total_cmp(&off(b));
        let to = ends()
            .find(|at| off(at) > far - 0.05 && clear(at))
            // Half as far will do if that keeps it away from a friend.
            .or_else(|| ends().filter(|at| off(at) > 0.5 * far && clear(at)).max_by(furthest))
            .or_else(|| ends().find(|at| off(at) > far - 0.05))
            .or_else(|| ends().max_by(furthest));
        let way = to.map_or(throw, |to| (to - start).normalize_or_zero());
        // On a wet floor just as far: slower, and for longer.
        p.vel = way * far * throw_decay(ground.place);
        p.aim = yaw_of(way);
        p.vy = if high { HIGH_BAT_VY } else { BAT_VY };
        let in_the_air = (p.vy + (p.vy * p.vy + 2.0 * GRAVITY * p.y).sqrt()) / GRAVITY;
        p.mind = Mind::Tumble { t: 0.0, total: in_the_air.max(BAT_TUMBLE) + KNOCK_LIES };
        dir(p.aim)
    }

    fn strike_piece(&mut self, player: usize, i: usize, swing: Option<Swing>, way: f32, centre: f32) {
        let origin = self.world.players[player].pos;
        let swing_id = self.swings[player].id;
        let p = &self.world.pieces[i];
        let (pos, yaw, kind, parts, id) = (p.pos, p.yaw, p.kind, p.parts, p.id);
        self.swings[player].hit.push(id);
        self.swings[player].landed = true;
        self.extra[i].hit_at = self.world.tick;

        let outward = (pos - origin).try_normalize().unwrap_or(dir(centre));
        // Direction of blade travel: the samurai's lateral axis for a slash, the tangent for a spin.
        let axis = match swing {
            Some(_) => left(centre) * way,
            None => left(yaw_of(outward)) * way,
        };
        // A cut is made however full the floor is: what is too much of it runs home or crumbles afterwards.
        let outcome = choose_seam(kind, parts, swing, pos, yaw, axis);
        // How far to throw sideways so that the lane ahead is clear.
        let clear = match swing {
            Some(_) => (LANE_HALF - (pos - origin).dot(axis)).clamp(0.5, 3.0),
            // A spin clears a pocket: further out, so that walking legs cannot stroll straight back in.
            None => 2.4,
        };
        let push = match swing {
            Some(_) => axis * clear * THROW_DECAY,
            None => (outward * 0.8 + axis * 0.6) * clear * THROW_DECAY,
        };
        match outcome {
            Outcome::Bat { high, strong } => {
                let throw = match swing {
                    Some(_) => (axis + dir(centre) * 0.35).normalize_or_zero(),
                    None => (outward + axis * 0.7).normalize_or_zero(),
                };
                let throw = self.knock(i, origin, throw, high, strong);
                self.extra[i].drive = 0.0;
                let at = [pos.x, self.world.pieces[i].y + 0.4, pos.y];
                self.events.push(Event::Bat { player: player as u8, piece: id, at, dir: throw });
            }
            Outcome::Cut { seam, loose, trip } => {
                let old = self.world.pieces[i].clone();
                // The speed the legs were making, which they keep.
                let heading = match old.mind {
                    Mind::Strike { .. } => old.aim,
                    _ if old.vel.length_squared() > 0.04 => yaw_of(old.vel),
                    _ => old.yaw,
                };
                let speed = match old.mind {
                    Mind::Strike { attack: AttackKind::Dash, .. } => DASH_SPEED * 0.6,
                    _ => old.vel.length().clamp(crate::mind::walk_speed(Shape::Legs, old.kind), DASH_SPEED * 0.6),
                };
                let kept = if seam == Seam::Hips { Parts::LEG_L } else { old.parts.without(loose) };
                let new_id = self.next_id;
                self.next_id += 1;

                let mut piece = old.clone();
                piece.id = new_id;
                piece.parts = loose;
                piece.shape = shape_of(loose);
                piece.settle();
                piece.born_swing = swing_id;
                piece.phase = self.rng.f32();
                piece.mind = Mind::Tumble { t: 0.0, total: SPLIT_TUMBLE };
                piece.y = old.y.max(match seam {
                    Seam::Waist => 0.0,
                    _ => seam_height(seam, old.parts) * 0.6,
                });
                piece.vy = CUT_POP_LOOSE;
                let mut extra = Extra { hit_at: self.world.tick, loose_at: self.world.tick, ..Extra::default() };
                // Arms and hands fly along the swing; legs carry on the way they were going.
                piece.vel = match piece.shape {
                    Shape::Legs => push,
                    _ => push + axis * 3.0 + outward,
                };
                if piece.shape == Shape::Legs {
                    piece.aim = heading;
                    piece.yaw = heading;
                    extra.drive = speed;
                }

                let p = &mut self.world.pieces[i];
                p.parts = kept;
                p.shape = shape_of(kept);
                p.settle();
                p.born_swing = swing_id;
                p.vy = CUT_POP_KEPT;
                p.vel = match seam {
                    Seam::Waist => push,
                    // The body left behind by an arm only has to get out of the way.
                    _ => push * 0.9,
                };
                p.mind = if trip { Mind::Tripped { t: 0.0, total: TRIP_TIME } } else { Mind::Tumble { t: 0.0, total: SPLIT_TUMBLE } };
                let kept_id = p.id;
                self.extra[i].drive = 0.0;
                if crate::home::is_small(p.shape) {
                    // A leg of a pair cut in two, or an arm that has lost its hand: it has lain there since this.
                    self.extra[i].loose_at = self.world.tick;
                }
                if seam == Seam::Hips {
                    // Apart to the left and right of the blow, each to the side it is on: there is a gap to run through where they stood.
                    let side = left(yaw_of(outward));
                    let side = if left(old.yaw).dot(side) >= 0.0 { side } else { -side };
                    p.vel = side * LANE_HALF * THROW_DECAY;
                    piece.vel = -p.vel;
                }
                self.world.pieces.push(piece);
                self.extra.push(extra);
                self.swings[player].hit.push(new_id);
                let at = [pos.x, old.y + seam_height(seam, old.parts), pos.y];
                self.events.push(Event::Cut {
                    player: player as u8,
                    seam,
                    kind: old.kind,
                    kept: kept_id,
                    loose: new_id,
                    at,
                    dir: push.normalize_or_zero(),
                });
            }
        }
    }
}

fn wrap_from(a: f32, from: f32) -> f32 {
    wrap(a - from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    #[test]
    fn a_shape_follows_from_the_parts() {
        let hand = Parts::PALM_R.with(Parts::FINGERS_R);
        for (parts, shape) in [
            (Parts::ALL, Shape::Whole),
            (Parts::ALL.without(Parts::ARM_L), Shape::Whole),
            (Parts::ALL.without(Parts::LEGS), Shape::Upper),
            (Parts::LEGS, Shape::Legs),
            (Parts::LEG_L, Shape::Leg),
            (Parts::LEG_R, Shape::Leg),
            (Parts::LEG_L.with(Parts::LEG_R), Shape::Legs),
            (Parts::ARM_R.with(hand), Shape::Arm),
            (Parts::ARM_R, Shape::Sleeve),
            (hand, Shape::Hand),
            (Parts::PALM_R, Shape::Palm),
            (Parts::FINGERS_R, Shape::Fingers),
        ] {
            assert_eq!(shape_of(parts), shape, "{parts:?}");
        }
    }

    /// A blow, or what a Rammer throws aside, goes as far on the wet floor of the Bathhouse as at the fair.
    #[test]
    fn what_is_knocked_goes_as_far_on_a_wet_floor() {
        type Blow = fn(&mut Sim);
        let blows: [(Blow, f32, f32); 3] = [
            // A twentieth is lost by slowing down in steps of a tick.
            (|s| _ = s.knock(0, vec2(-6.0, s.world.pieces[0].pos.y), Vec2::X, false, false), 6.2, 0.3),
            (|s| _ = s.knock(0, vec2(-6.0, s.world.pieces[0].pos.y), Vec2::X, false, true), 6.2 * 1.4, 0.4),
            // It gets up while the last of it is still to go.
            (|s| s.fling(0, Vec2::X, 4.0, 99), 4.0, 0.3),
        ];
        for (blow, far, less) in blows {
            // Down the middle of the street, and along the pools.
            for (place, at) in [(Place::Fair, vec2(-5.0, 0.0)), (Place::Bath, vec2(-5.0, 7.0))] {
                let mut s = Sim::new(RunConfig { place, scenario: Scenario::Quiet, ..RunConfig::default() });
                s.world.players[0].pos = vec2(15.0, -7.0);
                let p = &mut s.world.pieces[0];
                (p.parts, p.shape, p.pos, p.vel) = (Parts::HEAD_TORSO, Shape::Upper, at, Vec2::ZERO);
                blow(&mut s);
                while matches!(s.world.pieces[0].mind, Mind::Tumble { .. }) {
                    s.step(&[]);
                }
                let went = s.world.pieces[0].pos.distance(at);
                assert!((far - less..far + 0.05).contains(&went), "{place:?}: {went} m of {far}");
            }
        }
    }

    /// Whoever is partly under a stall that has come down, and is knocked or thrown towards it, flies from where it gets out: what is in the way counts from
    /// there, so it goes to one side and all the way, on the side it was on.
    #[test]
    fn whoever_is_partly_under_a_stall_flies_from_where_it_gets_out() {
        for (i, stall) in crate::Arena::fair().stalls.iter().enumerate() {
            let (mid, half) = ((stall.min + stall.max) * 0.5, (stall.max - stall.min) * 0.5);
            let across = if half.x < half.y { Vec2::X } else { Vec2::Y };
            let from = [1.0, -1.0].into_iter().flat_map(|side| [0.05, 0.3, 0.6].map(|deep| (side, deep)));
            for (thrown, (side, deep)) in [true, false].into_iter().flat_map(|t| from.clone().map(move |f| (t, f))) {
                let who = format!("{} from side {side}, {deep} m deep, thrown by a Rammer: {thrown}", stall.id);
                let mut s = Sim::new(RunConfig { scenario: Scenario::Quiet, ..RunConfig::default() });
                let out = across * side;
                let at = mid + out * (half.dot(across) + radius_of(Shape::Upper) - deep);
                s.world.players[0].pos = vec2(15.0, 0.0);
                s.world.stalls[i] = Stall::Down { left: STALL_DOWN };
                let p = &mut s.world.pieces[0];
                (p.parts, p.shape, p.pos, p.vel) = (Parts::HEAD_TORSO, Shape::Upper, at, Vec2::ZERO);
                let far = if thrown { 2.0 } else { 6.2 };
                // Thrown it is not quite straight at the stall: that far to one side there is room.
                let at = if thrown { at - across.perp() * 0.5 } else { at };
                s.world.pieces[0].pos = at;
                if thrown {
                    s.fling(0, (across.perp() * 1.7 - out).normalize(), far, 99);
                } else {
                    s.knock(0, at + out, -out, false, false);
                }
                while matches!(s.world.pieces[0].mind, Mind::Tumble { .. }) {
                    s.step(&[]);
                    assert!((s.world.pieces[0].pos - mid).dot(out) > 0.0, "{who}: on the far side");
                }
                let went = s.world.pieces[0].pos.distance(at);
                assert!(went > 0.8 * far, "{who}: {went} m of {far}");
            }
        }
    }
}
