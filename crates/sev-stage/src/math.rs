//! Small maths for posing: angles, rotation vectors, springs that cannot blow up, and two-bone limbs.

use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

pub fn rx(a: f32) -> Quat {
    Quat::from_rotation_x(a)
}
pub fn ry(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}
pub fn rz(a: f32) -> Quat {
    Quat::from_rotation_z(a)
}
pub fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
pub fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0.0, v.y)
}
/// Unit ground vector for a yaw.
pub fn heading(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}
/// Unit vector for a yaw and an elevation above the ground.
pub fn aimed(yaw: f32, pitch: f32) -> Vec3 {
    heading(yaw) * pitch.cos() + Vec3::Y * pitch.sin()
}
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
pub fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
/// How far `x` is from `a` to `b`, clamped.
pub fn span(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
pub fn ramp(a: f32, b: f32, x: f32) -> f32 {
    smooth(span(a, b, x))
}
pub fn ease_out(x: f32) -> f32 {
    let x = 1.0 - x.clamp(0.0, 1.0);
    1.0 - x * x * x
}
pub fn ease_in(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * x
}
/// Up and down again: 0 at both ends, 1 in the middle.
pub fn arch(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * PI).sin()
}
/// Fraction of the way to go in `dt` at this rate.
pub fn chase(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}
/// A cheap repeatable random number in 0..1.
pub fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    (x & 0xffff) as f32 / 65536.0
}

/// Rotation vector (axis times angle) of the short way round.
pub fn log(q: Quat) -> Vec3 {
    let s = if q.w < 0.0 { -1.0 } else { 1.0 };
    let v = Vec3::new(q.x, q.y, q.z) * s;
    let w = q.w * s;
    let n = v.length();
    if n < 1e-6 {
        v * 2.0
    } else {
        v * (2.0 * n.atan2(w) / n)
    }
}
pub fn exp(v: Vec3) -> Quat {
    let a = v.length();
    if a < 1e-6 {
        Quat::from_xyzw(v.x * 0.5, v.y * 0.5, v.z * 0.5, 1.0).normalize()
    } else {
        let (s, c) = (a * 0.5).sin_cos();
        let k = s / a;
        Quat::from_xyzw(v.x * k, v.y * k, v.z * k, c)
    }
}

/// Between two turns that both go on changing. The short way round becomes the long one while a limb is half way, and whoever looks for the short
/// one anew in every picture has it on the other side in the next: this goes on round the side it began on.
#[derive(Clone, Copy)]
pub struct Between(Quat);

impl Between {
    pub const NEW: Between = Between(Quat::IDENTITY);

    /// `k` of the way from the one to the other, 0 to 1. At either end nobody can see which way round it goes, and it is the short one again.
    pub fn at(&mut self, from: Quat, to: Quat, k: f32) -> Quat {
        let way = to * from.conjugate();
        let side = if k > 0.0 && k < 1.0 { self.0.dot(way) } else { way.w };
        self.0 = if side < 0.0 { -way } else { way };
        let axis = self.0.xyz();
        let sine = axis.length();
        if sine < 1e-6 {
            return if k < 0.5 { from } else { to };
        }
        let angle = 2.0 * sine.atan2(self.0.w);
        (exp(axis * (angle * k / sine)) * from).normalize()
    }
}

/// The rotation whose +Z is `z` and whose +Y is as near `y` as it can be.
pub fn look(z: Vec3, y: Vec3) -> Quat {
    let z = z.try_normalize().unwrap_or(Vec3::Z);
    let mut x = y.cross(z);
    if x.length_squared() < 1e-6 {
        x = if z.y.abs() < 0.9 { Vec3::Y.cross(z) } else { Vec3::X - z * z.x };
    }
    let x = x.normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize()
}

/// The rotation that takes -Y to `down`, keeping +X as near `x` as it can.
pub fn hang(down: Vec3, x: Vec3) -> Quat {
    let y = -down.try_normalize().unwrap_or(Vec3::NEG_Y);
    let mut z = x.cross(y);
    if z.length_squared() < 1e-6 {
        z = if y.x.abs() < 0.9 { Vec3::X.cross(y) } else { Vec3::Z };
    }
    let z = z.normalize();
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z)).normalize()
}

/// Damped spring towards a goal, solved implicitly: stable for any step.
pub fn spring(x: &mut f32, v: &mut f32, goal: f32, omega: f32, zeta: f32, dt: f32) {
    let f = 1.0 + 2.0 * dt * zeta * omega;
    let oo = omega * omega;
    let det = f + dt * dt * oo;
    let nx = (f * *x + dt * *v + dt * dt * oo * goal) / det;
    *v = (*v + dt * oo * (goal - *x)) / det;
    *x = nx;
}

pub fn spring3(x: &mut Vec3, v: &mut Vec3, goal: Vec3, omega: f32, zeta: f32, dt: f32) {
    let f = 1.0 + 2.0 * dt * zeta * omega;
    let oo = omega * omega;
    let det = f + dt * dt * oo;
    let nx = (f * *x + dt * *v + dt * dt * oo * goal) / det;
    *v = (*v + dt * oo * (goal - *x)) / det;
    *x = nx;
}

/// The same for a rotation. `v` is an angular velocity in the frame `q` turns in; at most `limit` radians are ever left between the two.
pub fn spring_turn(q: &mut Quat, v: &mut Vec3, goal: Quat, omega: f32, zeta: f32, limit: f32, dt: f32) {
    let off = log(goal * q.conjugate());
    let f = 1.0 + 2.0 * dt * zeta * omega;
    let oo = omega * omega;
    *v = (*v + off * (dt * oo)) / (f + dt * dt * oo);
    *q = (exp(*v * dt) * *q).normalize();
    let off = log(goal * q.conjugate());
    let a = off.length();
    if a > limit {
        *q = (exp(-off * (limit / a)) * goal).normalize();
        *v *= 0.6;
    }
}

/// Two bones with a hinge between them.
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    /// From the first joint to the second, and from the second to the end, in the rest pose.
    pub a: Vec3,
    pub b: Vec3,
    la: f32,
    lb: f32,
    inv_a: Quat,
    inv_b: Quat,
}

pub struct Bent {
    pub first: Quat,
    pub second: Quat,
}

fn basis(axis: Vec3, dir: Vec3) -> Quat {
    let u = (axis - dir * axis.dot(dir)).try_normalize().unwrap_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(u, dir, u.cross(dir))).normalize()
}

impl Limb {
    /// `hinge` is the axis about which the second bone folds in the rest pose: +X for a knee, -X for an elbow.
    pub fn new(a: Vec3, b: Vec3, hinge: Vec3) -> Limb {
        let (la, lb) = (a.length().max(0.01), b.length().max(0.01));
        let safe = |v: Vec3| v.try_normalize().unwrap_or(Vec3::NEG_Y);
        Limb { a, b, la, lb, inv_a: basis(hinge, safe(a)).conjugate(), inv_b: basis(hinge, safe(b)).conjugate() }
    }
    pub fn reach(&self) -> f32 {
        self.la + self.lb
    }
    /// Where the end is, with the first joint at `from` and the bones turned so.
    pub fn end(&self, from: Vec3, bent: &Bent) -> Vec3 {
        from + bent.first * self.a + bent.second * self.b
    }
    /// Rotations (in the frame of the points) that put the end at `to`, or as near as it goes, with the middle joint bulging towards `pole`.
    pub fn solve(&self, from: Vec3, to: Vec3, pole: Vec3) -> Bent {
        let t = (to - from).try_normalize().unwrap_or(Vec3::NEG_Y);
        self.bend(from, to, pole.cross(t))
    }
    /// The same, folding about `hinge`: a knee's points to the body's left, whatever the leg is up to. Unlike a pole it only
    /// loses its way when the limb points along it.
    pub fn bend(&self, from: Vec3, to: Vec3, hinge: Vec3) -> Bent {
        let d = to - from;
        let far = self.reach() * 0.999;
        let near = (self.la - self.lb).abs() + 0.02;
        let dist = d.length().clamp(near, far);
        let t = d.try_normalize().unwrap_or(Vec3::NEG_Y);
        let mut side = hinge - t * hinge.dot(t);
        if side.length_squared() < 1e-5 {
            side = Vec3::X.cross(t);
            if side.length_squared() < 1e-5 {
                side = Vec3::Z.cross(t);
            }
        }
        let n = side.normalize();
        // The part of the pole across the limb.
        let p = t.cross(n);
        let c = ((self.la * self.la + dist * dist - self.lb * self.lb) / (2.0 * self.la * dist)).clamp(-1.0, 1.0);
        let s = (1.0 - c * c).max(0.0).sqrt();
        let d1 = t * c + p * s;
        let d2 = ((t * dist - d1 * self.la) / self.lb).normalize_or(t);
        Bent { first: basis(n, d1) * self.inv_a, second: basis(n, d2) * self.inv_b }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_exp_are_inverse() {
        for v in [v3(0.3, -0.7, 1.1), v3(0.0, 0.0, 0.0), v3(1e-8, 0.0, 0.0), v3(0.0, 3.0, 0.0)] {
            assert!((log(exp(v)) - v).length() < 1e-4, "{v}");
        }
    }

    #[test]
    fn between_two_turns_it_keeps_to_its_side() {
        let mut way = Between::NEW;
        // The goal turns on past half a circle while half of the way is shown.
        for n in 0..60 {
            let a = n as f32 * 0.1;
            let shown = way.at(rx(0.3), ry(a) * rx(0.3), 0.5);
            let want = ry(a * 0.5) * rx(0.3);
            assert!(log(shown * want.conjugate()).length() < 1e-3, "{a}: {shown} for {want}");
        }
        // Once it is there it takes the short way back.
        let goal = ry(5.0);
        assert!(log(way.at(Quat::IDENTITY, goal, 1.0) * goal.conjugate()).length() < 1e-3);
        assert!(log(way.at(Quat::IDENTITY, goal, 0.5) * ry(0.5 * (5.0 - TAU)).conjugate()).length() < 1e-3);
        assert_eq!(way.at(goal, goal, 0.3), goal);
    }

    #[test]
    fn frames_point_where_asked() {
        let q = look(v3(1.0, 0.2, -0.4), Vec3::Y);
        assert!((q * Vec3::Z - v3(1.0, 0.2, -0.4).normalize()).length() < 1e-5);
        let q = hang(v3(0.2, -0.5, 0.8), Vec3::X);
        assert!((q * Vec3::NEG_Y - v3(0.2, -0.5, 0.8).normalize()).length() < 1e-5);
        assert!((look(aimed(0.7, 0.0), Vec3::Y) * Vec3::Z - ry(0.7) * Vec3::Z).length() < 1e-5);
    }

    #[test]
    fn limbs_reach_and_bend_the_right_way() {
        // A leg: knee in front.
        let leg = Limb::new(v3(0.02, -0.3, 0.0), v3(0.02, -0.27, 0.0), Vec3::X);
        for to in [v3(0.1, -0.4, 0.2), v3(0.0, -0.5, -0.1), v3(-0.1, -0.2, 0.3)] {
            let b = leg.solve(Vec3::ZERO, to, Vec3::Z);
            let knee = b.first * leg.a;
            assert!((knee + b.second * leg.b - to).length() < 1e-3);
            assert!(knee.z > to.z * 0.5 - 0.01, "knee goes forward");
        }
        // Straight down is the rest pose.
        let b = leg.solve(Vec3::ZERO, v3(0.04, -0.57, 0.0), Vec3::Z);
        assert!(log(b.first).length() < 0.12 && log(b.second).length() < 0.12, "{:?}", log(b.first));
        // An arm: elbow behind.
        let arm = Limb::new(v3(0.1, -0.2, 0.0), v3(0.05, -0.2, 0.0), Vec3::NEG_X);
        let to = v3(0.1, -0.1, 0.25);
        let b = arm.solve(Vec3::ZERO, to, v3(0.3, -0.5, -1.0));
        assert!((b.first * arm.a + b.second * arm.b - to).length() < 1e-3);
        let b = arm.solve(Vec3::ZERO, v3(0.15, -0.4, 0.0), Vec3::NEG_Z);
        assert!(log(b.first).length() < 0.2 && log(b.second).length() < 0.2);
        // Out of reach stretches towards it and stays finite.
        let b = arm.solve(Vec3::ZERO, v3(5.0, 0.0, 0.0), Vec3::NEG_Z);
        assert!((b.first * arm.a).normalize().dot(Vec3::X) > 0.99);
        assert!(arm.solve(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO).first.is_finite());
    }

    #[test]
    fn springs_survive_spikes() {
        for dt in [0.001, 0.016, 0.02, 0.1, 1.0] {
            let (mut x, mut v) = (0.0, 0.0);
            let (mut q, mut w) = (Quat::IDENTITY, v3(30.0, -20.0, 5.0));
            for _ in 0..3000 {
                spring(&mut x, &mut v, 1.0, 30.0, 0.3, dt);
                spring_turn(&mut q, &mut w, ry(1.0), 30.0, 0.3, 2.0, dt);
                assert!(x.abs() < 3.0 && q.is_finite());
            }
            assert!((x - 1.0).abs() < 0.01 && log(q * ry(-1.0)).length() < 0.01, "dt {dt}");
        }
    }
}
