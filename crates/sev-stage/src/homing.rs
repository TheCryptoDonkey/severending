//! Small parts that go home: how they run there, hand or foot first, and how a limb goes on to somebody who walks on meanwhile.
//! Both are laid over what a body does anyway, which goes on underneath: once it is over, nothing of it is left.

use crate::math::*;
use crate::paint;
use crate::pose::{arm_joints, leg_joints, out, squash, tip_lift, LEFT, RIGHT};
use crate::rig::{parent, part_of, root_joint, ZombieRig, J, JN};
use glam::{Quat, Vec2, Vec3};
use sev_sim::{tune, Parts, Piece, Shape, ZombieKind};
use std::f32::consts::{PI, TAU};

/// Seconds from whatever it was doing to running, and back.
const TURN: f32 = 0.14;
/// Seconds of perking up as it sets out.
const PERK: f32 = 0.18;

/// How a part runs: metres to a stride, the share of it that fingers or foot are down, how high it goes between, and where they come down and
/// leave, from the middle of the piece.
struct Gait {
    stride: f32,
    duty: f32,
    lift: f32,
    mid: f32,
}

fn gait(shape: Shape, kind: ZombieKind) -> Gait {
    match (shape, kind) {
        (Shape::Leg, _) => Gait { stride: 1.9, duty: 0.30, lift: 0.08, mid: 0.0 },
        (Shape::Sleeve, _) => Gait { stride: 0.95, duty: 0.28, lift: 0.09, mid: 0.14 },
        // A glove has no fingers to run on: it goes over its knuckles.
        (_, ZombieKind::Boxer | ZombieKind::Rammer) => Gait { stride: 1.05, duty: 0.22, lift: 0.11, mid: 0.06 },
        (Shape::Arm, _) => Gait { stride: 1.2, duty: 0.32, lift: 0.13, mid: 0.20 },
        _ => Gait { stride: 1.1, duty: 0.30, lift: 0.19, mid: 0.06 },
    }
}

/// Bones hung on one another in the frame of the run, their topmost joint in the middle.
struct Hung {
    at: [Vec3; JN],
    turn: [Quat; JN],
    /// Middle of the ball that rolls over the floor: tips of the fingers, front of a glove, end of a sleeve. How big, and how far it has rolled.
    ball: Vec3,
    r: f32,
    lean: f32,
}

/// What a hand of the models stands on, truer than the balls it is thrown about with: points along the bone and out towards the palm. The hand of a
/// Shuffler's left arm; those of the others are like it but for the size, and a glove is a thing of its own.
const PALM: [(f32, f32); 2] = [(0.064, 0.110), (0.147, 0.083)];
const TIPS: [(f32, f32); 3] = [(0.142, 0.147), (0.160, 0.133), (0.205, 0.042)];
const GLOVE_PALM: [(f32, f32); 2] = [(0.145, 0.181), (0.276, 0.113)];
const GLOVE_FRONT: [(f32, f32); 4] = [(0.0, 0.178), (0.070, 0.177), (0.127, 0.142), (0.200, 0.040)];

/// How much larger than that left hand palm and fingers are.
fn hand_size(kind: ZombieKind, side: usize) -> (f32, f32) {
    match kind {
        ZombieKind::Shuffler if side == RIGHT => (1.13, 1.245),
        ZombieKind::Shuffler | ZombieKind::Boxer => (1.0, 1.0),
        ZombieKind::Rammer => (1.1, 1.1),
        ZombieKind::Lobber if side == RIGHT => (1.72, 1.85),
        ZombieKind::Lobber => (0.78, 0.76),
        ZombieKind::Sprinter => (0.92, 0.91),
        ZombieKind::Hugger | ZombieKind::Stitcher => (1.5, 1.70),
        ZombieKind::Drummer => (0.95, 0.955),
    }
}

fn side_of(parts: Parts) -> usize {
    if parts.any(Parts::ARM_L.with(Parts::PALM_L).with(Parts::FINGERS_L).with(Parts::LEG_L)) {
        LEFT
    } else {
        RIGHT
    }
}

/// The lowest point of these joints.
fn lowest(rig: &ZombieRig, p: &Piece, at: &[Vec3; JN], turn: &[Quat; JN]) -> f32 {
    let s = side_of(p.parts);
    let [_, _, palm, fingers] = arm_joints(s).map(|j| j as usize);
    let (big, long) = hand_size(p.kind, s);
    let glove = matches!(p.kind, ZombieKind::Boxer | ZombieKind::Rammer);
    let of_palm: &[_] = if glove { &GLOVE_PALM } else { &PALM };
    let of_fingers: &[_] = if glove { &GLOVE_FRONT } else { &TIPS };
    let hand = [(palm, of_palm, big), (fingers, of_fingers, long)];
    let points = hand.iter().filter(|h| p.parts.any(part_of(h.0))).flat_map(|&(j, all, size)| {
        all.iter().map(move |&(along, out_of)| at[j].y + (turn[j] * v3(-out(s) * out_of * size, -along * size, 0.0)).y)
    });
    let others = |j: usize| p.parts.any(part_of(j)) && j != palm && j != fingers;
    let balls = rig.bumps.iter().filter(|b| others(b.joint)).map(|b| at[b.joint].y + (turn[b.joint] * b.at).y - b.r);
    points.chain(balls).fold(f32::MAX, f32::min)
}

pub struct Homing {
    /// It runs. Otherwise it is only being shown the way back to an ordinary part.
    pub on: bool,
    /// How much of the running shows, 0 to 1.
    k: f32,
    t: f32,
    /// Strides covered.
    cycle: f32,
    /// Which way it runs.
    yaw: f32,
    /// How high it leaps, 0 to 1. Whoever is stopped in the air comes down as its run fades, not in one picture.
    go: f32,
    /// Where on the floor its fingers or foot were put down.
    grip: Option<Vec2>,
    /// Where its topmost joint, or its foot, was as they left the floor, from the middle of the piece in the frame of the run.
    from: Option<Vec2>,
    /// Which way round each joint goes from what it would do otherwise.
    ways: [Between; JN],
    pub scale: Vec3,
}

/// A direction in the forward plane, `a` above the horizon ahead.
fn ahead(a: f32) -> Vec3 {
    v3(0.0, a.sin(), a.cos())
}

fn over(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

impl Homing {
    /// `fuss`: it perks up as it sets out. Whoever has only waited does not.
    pub fn new(p: &Piece, fuss: bool) -> Homing {
        // Off with a leap: nothing is put down until it runs.
        Homing {
            on: true,
            k: 0.0,
            t: if fuss { 0.0 } else { PERK },
            cycle: gait(p.shape, p.kind).duty,
            yaw: p.yaw,
            go: 0.0,
            grip: None,
            from: None,
            ways: [Between::NEW; JN],
            scale: Vec3::ONE,
        }
    }

    /// It sets out once more, before the last time has quite faded.
    pub fn perk_up(&mut self) {
        self.t = 0.0;
    }

    /// One picture on, over where every joint of the part would be otherwise. `on`: it runs. `went` is how far it has come. False once nothing of it
    /// is left.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, p: &Piece, rig: &ZombieRig, on: bool, went: Vec2, dt: f32, at: &mut [Vec3; JN], turn: &mut [Quat; JN]) -> bool {
        self.t += dt;
        let far = went.length();
        let speed = if dt > 0.0 { far / dt } else { tune::HOME_SPEED };
        self.on = on;
        self.k = (self.k + if self.on { dt } else { -dt } / TURN).clamp(0.0, 1.0);
        if !self.on && self.k <= 0.0 {
            return false;
        }

        let g = gait(p.shape, p.kind);
        self.cycle += far / g.stride;
        let phase = self.cycle.fract();
        let down = phase < g.duty;
        if far > 0.2 * dt && dt > 0.0 {
            // With something on the floor it does not turn on it.
            let way = went.x.atan2(went.y);
            self.yaw = wrap(self.yaw + wrap(way - self.yaw) * chase(if down { 5.0 } else { 22.0 }, dt));
        }
        if self.on {
            self.go = span(0.3, 2.5, speed);
        }
        let perk = arch(span(0.0, PERK, self.t));
        self.scale = squash(1.0 + 0.16 * perk);
        let half = g.duty * g.stride * 0.5;
        // Of the time its fingers or foot are down, or of that in the air.
        let u = if down { phase / g.duty } else { (phase - g.duty) / (1.0 - g.duty) };
        // Off the floor and back on it at once: what is only just above it would seem to drag.
        let lift = if down { 0.0 } else { g.lift * arch(u).sqrt() * self.go } + 0.10 * perk;
        let size = paint::variety(p.origin).1;
        let frame = ry(self.yaw);
        let local = |v: Vec2| over(frame.conjugate() * flat(v));

        let (hung, root) = if p.shape == Shape::Leg {
            self.leg(p, rig, &g, down, u, lift, size, &local)
        } else {
            let now = arm(p, rig, down, u, self.cycle);
            // The ball on the end rolls over the floor, and all the rest over it.
            let roll = |h: &Hung, first: f32| h.r * (h.lean - first);
            let first = arm(p, rig, true, 0.0, self.cycle);
            let on_floor = Vec2::new(0.0, g.mid + half * if down { 1.0 - 2.0 * u } else { 1.0 });
            let root = if down {
                let rolled = Vec2::new(0.0, roll(&now, first.lean));
                let grip = self.hold(p, on_floor, rolled, frame);
                let root = local(grip - p.pos) + rolled - over(now.ball) * size;
                self.from = Some(root);
                root
            } else {
                self.grip = None;
                let to = on_floor - over(first.ball) * size;
                self.from.unwrap_or(to).lerp(to, smooth(u))
            };
            let low = lowest(rig, p, &now.at, &now.turn).min(if p.shape == Shape::Sleeve { now.ball.y - now.r } else { f32::MAX });
            (now, v3(root.x, lift - low, root.y))
        };

        // Bone by bone between the two, so that none of them gets any longer.
        let k = smooth(self.k);
        let top = root_joint(p.parts);
        let base = flat(p.pos) + Vec3::Y * p.y;
        for j in (0..JN).filter(|&j| p.parts.any(part_of(j))) {
            turn[j] = self.ways[j].at(turn[j], frame * hung.turn[j], k);
            at[j] = match parent(j).filter(|_| j != top) {
                Some(up) => at[up] + turn[up] * rig.offset[j],
                None => at[j].lerp(base + frame * root, k),
            };
        }
        let low = lowest(rig, p, at, turn);
        if low < 0.0 {
            (0..JN).filter(|&j| p.parts.any(part_of(j))).for_each(|j| at[j].y -= low);
        }
        true
    }

    /// Where it holds on to the floor: where it was put down, unless it has been pushed out of reach of that.
    fn hold(&mut self, p: &Piece, on_floor: Vec2, rolled: Vec2, frame: Quat) -> Vec2 {
        let meant = p.pos + over(frame * v3(on_floor.x - rolled.x, 0.0, on_floor.y - rolled.y));
        let grip = self.grip.filter(|g| g.distance(meant) < 0.3).unwrap_or(meant);
        self.grip = Some(grip);
        grip
    }

    /// One leg in long low leaps, its hip well in front.
    #[allow(clippy::too_many_arguments)]
    fn leg(
        &mut self,
        p: &Piece,
        rig: &ZombieRig,
        g: &Gait,
        down: bool,
        u: f32,
        lift: f32,
        size: f32,
        local: &dyn Fn(Vec2) -> Vec2,
    ) -> (Hung, Vec3) {
        let s = side_of(p.parts);
        let joints = leg_joints(s).map(|j| j as usize);
        let high = rig.ankle + rig.leg[s].reach();
        let half = g.duty * g.stride * 0.5;
        // Off over the toes, but no higher than a long shoe lets it.
        let most = 0.75 * (0.28 / rig.toe[s]).min(1.0);
        let (sole, pitch, up) = if down {
            let pitch = most * ramp(0.5, 1.0, u);
            // The toes stay where they are as the heel comes up.
            let rolled = Vec2::new(0.0, rig.toe[s] * (1.0 - pitch.cos()) + rig.ankle * pitch.sin());
            let on_floor = Vec2::new(0.0, half * (1.0 - 2.0 * u));
            let grip = self.hold(p, on_floor + rolled, rolled, ry(self.yaw));
            let sole = local(grip - p.pos) + rolled;
            self.from = Some(sole);
            (sole, pitch, 0.0)
        } else {
            self.grip = None;
            let from = self.from.unwrap_or(Vec2::new(0.0, -half));
            let k = lerp(u, smooth(u), 0.7);
            // The heel up behind, then the whole foot out in front.
            let pitch = most * (1.0 - smooth(u)) + 0.65 * arch(span(0.0, 0.75, u)) - 0.12 * arch(span(0.5, 1.0, u));
            (from.lerp(Vec2::new(0.0, half), k), pitch, 0.17 * arch(u).powf(0.8))
        };
        let give = if down { 0.07 * arch(u) } else { 0.0 };
        let hip = v3(0.0, high * (0.84 - give) + lift, 0.13);
        let ankle = rig.ankle + tip_lift(pitch, rig.ankle, rig.toe[s]) + up + lift;
        // This one's own size is about its hip.
        let to = v3((sole.x - hip.x) / size, ankle - hip.y, (sole.y - hip.z) / size);
        let bent = rig.leg[s].bend(Vec3::ZERO, to, Vec3::X);
        let mut h = Hung { at: [Vec3::ZERO; JN], turn: [Quat::IDENTITY; JN], ball: Vec3::ZERO, r: 0.0, lean: 0.0 };
        for (j, q) in joints.into_iter().zip([bent.first, bent.second, rx(pitch)]) {
            h.turn[j] = q;
        }
        h.at[joints[1]] = h.turn[joints[0]] * rig.offset[joints[1]];
        h.at[joints[2]] = h.at[joints[1]] + h.turn[joints[1]] * rig.offset[joints[2]];
        // What is down is on the floor, however far the leg has to reach.
        let low = lowest(rig, p, &h.at, &h.turn);
        let y = if down { lift - low } else { hip.y.max(-low) };
        (h, v3(hip.x, y, hip.z))
    }
}

/// An arm or a hand on the gallop: reaches out flat, digs its fingers in, pulls itself over them, gathers in the air. Whatever hangs on the wrist
/// streams out behind, up off the floor, and wags. Without a hand the forearm does it.
fn arm(p: &Piece, rig: &ZombieRig, down: bool, u: f32, cycle: f32) -> Hung {
    let s = side_of(p.parts);
    let [upper, fore, palm, fingers] = arm_joints(s).map(|j| j as usize);
    let mut h = Hung { at: [Vec3::ZERO; JN], turn: [Quat::IDENTITY; JN], ball: Vec3::ZERO, r: 0.05, lean: 0.0 };
    // From one end of a hold to the other, and back through the air with something added on the way.
    let swing = |a: f32, b: f32, more: f32| if down { lerp(a, b, u) } else { lerp(b, a, smooth(u)) + more * arch(u) };
    let beat = (cycle.fract() - 0.1) * TAU;
    let wag = 0.16 * (cycle * PI).sin();
    let hang_on = |h: &mut Hung, j: usize, from: usize| h.at[j] = h.at[from] + h.turn[from] * rig.offset[j];
    if p.shape == Shape::Sleeve {
        // The end of the forearm for a foot: put down in front, left behind.
        let foot = swing(-0.95, -2.15, 0.25);
        let tail = 0.30 + 0.30 * beat.sin();
        h.turn[upper] = hang(ry(wag) * ahead(-tail), Vec3::X);
        h.turn[fore] = hang(ahead(foot), h.turn[upper] * Vec3::X);
        hang_on(&mut h, fore, upper);
        h.r = 0.08;
        h.ball = h.at[fore] + h.turn[fore] * (rig.offset[palm] * 0.95);
        h.lean = -foot;
        return h;
    }
    let glove = matches!(p.kind, ZombieKind::Boxer | ZombieKind::Rammer);
    // How the back of the hand lies, and how far the fingers are bent from it.
    let (back, bend) = if glove {
        (swing(-0.10, -0.95, 0.30), 0.12)
    } else if p.shape == Shape::Hand {
        // Small, so it throws itself about the more.
        (swing(0.10, -0.80, 0.60), swing(0.10, 0.95, 0.10))
    } else {
        (swing(0.0, -0.60, 0.50), swing(0.10, 0.80, 0.20))
    };
    // Hands have their palm to the body: see `hang`.
    let hand = hang(ahead(back), ahead(back - PI * 0.5) * -out(s));
    if p.parts.any(part_of(upper)) {
        let (lower, tail) = (0.66 + 0.34 * (beat + 0.4).sin(), 0.30 + 0.60 * (beat - 0.9).sin());
        h.turn[upper] = hang(ry(wag) * ahead(-tail), Vec3::X);
        h.turn[fore] = hang(ry(wag * 0.4) * ahead(-lower), h.turn[upper] * Vec3::X);
        hang_on(&mut h, fore, upper);
        hang_on(&mut h, palm, fore);
    }
    h.turn[palm] = hand;
    h.turn[fingers] = hand * rz(-out(s) * bend);
    hang_on(&mut h, fingers, palm);
    let (along, out_of, r) = if glove { (0.03, 0.0, 0.178) } else { (0.150, 0.095, 0.055) };
    let long = hand_size(p.kind, s).1;
    h.ball = h.at[fingers] + h.turn[fingers] * (v3(-out(s) * out_of, -along, 0.0) * long);
    h.r = r * long;
    h.lean = bend - back;
    h
}

/// Seconds from the floor to the shoulder or the wrist, and how much sooner if its new body has no time for that.
const FIT: f32 = 0.32;
const HASTE: f32 = 2.5;
/// The share of it after which it is there. The rest is one swing too far and back.
const THERE: f32 = 0.70;

/// A limb on its way up to somebody who does not stop for it.
#[derive(Clone)]
pub struct Fit {
    parts: Parts,
    u: f32,
    /// Its new body falls, strikes or has been cut.
    pub hurry: bool,
    /// Where its topmost joint was, and how all of it was turned.
    at: Vec3,
    turn: [Quat; JN],
    /// Which way round each joint goes from there.
    ways: [Between; JN],
}

impl Fit {
    pub fn new(parts: Parts, at: &[Vec3; JN], turn: &[Quat; JN]) -> Fit {
        Fit { parts, u: 0.0, hurry: false, at: at[root_joint(parts)], turn: *turn, ways: [Between::NEW; JN] }
    }

    /// What of it goes with this much of its body: nothing, if it is that itself, or its body is gone.
    pub fn with(&self, parts: Parts) -> Option<Fit> {
        let top = root_joint(self.parts);
        let up = parent(top)?;
        let both = parts.any(part_of(top)) && parts.any(part_of(up));
        both.then(|| Fit { parts: Parts(self.parts.0 & parts.0), hurry: true, ..self.clone() })
    }

    /// Whether an end face is still open because of it.
    pub fn is_open(&self, shows: impl Fn(Parts) -> bool, body: Parts) -> bool {
        self.u < THERE && (shows(self.parts) || shows(body.without(self.parts)))
    }

    /// One picture on, over where its body has it. False once it is there.
    pub fn step(&mut self, rig: &ZombieRig, dt: f32, at: &mut [Vec3; JN], turn: &mut [Quat; JN]) -> bool {
        self.u += dt / FIT * if self.hurry { HASTE } else { 1.0 };
        if self.u >= 1.0 {
            return false;
        }
        let k = smooth(self.u / THERE);
        let top = root_joint(self.parts);
        let left = matches!(top, j if j == J::UpperL as usize || j == J::PalmL as usize);
        let base = parent(top).map_or(Quat::IDENTITY, |up| turn[up]);
        // Outwards, about the joint.
        let past = base * rz(if left { 0.45 } else { -0.45 } * arch(span(THERE, 1.0, self.u))) * base.conjugate();
        for j in (0..JN).filter(|&j| self.parts.any(part_of(j))) {
            turn[j] = self.ways[j].at(self.turn[j], past * turn[j], k);
            at[j] = match parent(j).filter(|_| j != top) {
                Some(up) => at[up] + turn[up] * rig.offset[j],
                None => self.at.lerp(at[j], k) + Vec3::Y * 0.18 * arch(k),
            };
        }
        true
    }
}
