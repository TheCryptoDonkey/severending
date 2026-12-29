// The fixtures exercise released source on a stationary flat, open patch.
// No graphics, physics engine, links, libc, external crates or sockets.
#![allow(dead_code, unused_variables, unused_assignments, unused_imports)]
extern crate self as glam;
extern crate self as sev_sim;
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}
impl Vec2 {
    const ZERO: Self = Self { x: 0., y: 0. };
    fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
    fn splat(v: f32) -> Self {
        Self { x: v, y: v }
    }
    fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }
    fn try_normalize(self) -> Option<Self> {
        (self.length() > 0.).then(|| self.normalize())
    }
    fn length_squared(self) -> f32 {
        self.dot(self)
    }
    fn length(self) -> f32 {
        self.length_squared().sqrt()
    }
    fn dot(self, r: Self) -> f32 {
        self.x * r.x + self.y * r.y
    }
    fn normalize(self) -> Self {
        self / self.length()
    }
    fn normalize_or_zero(self) -> Self {
        if self.length() > 0. {
            self.normalize()
        } else {
            Self::ZERO
        }
    }
    fn clamp_length_max(self, n: f32) -> Self {
        if self.length() > n {
            self.normalize() * n
        } else {
            self
        }
    }
}
impl std::ops::Div<f32> for Vec2 {
    type Output = Self;
    fn div(self, r: f32) -> Self {
        Self::new(self.x / r, self.y / r)
    }
}
impl std::ops::Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, r: f32) -> Self {
        Self::new(self.x * r, self.y * r)
    }
}
impl std::ops::MulAssign<f32> for Vec2 {
    fn mul_assign(&mut self, r: f32) {
        *self = *self * r;
    }
}
impl std::ops::Sub for Vec2 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self::new(self.x - r.x, self.y - r.y)
    }
}
include!(".build/types.inc");
pub mod tune {
    use super::{Place, MAX_PLAYERS};
    use std::f32::consts::PI;
    include!(".build/tune.inc");
}
pub mod wire {
    use super::*;
    include!(".build/wire.inc");
    include!("sidecar.rs");
}
pub mod snapshot {
    pub struct InputReport {
        pub epoch: u8,
        pub last_input: Option<u32>,
        pub last_action: u32,
        pub margin: i8,
    }
}
pub mod inputs {
    include!(".build/inputs.inc");
    include!("response_queue.rs");
}
pub mod late {
    include!(".build/late.inc");
}
mod window;
mod sim {
    use super::tune::*;
    use super::*;
    #[derive(Clone, Debug, PartialEq)]
    pub enum Event {
        Strike { piece: PieceId, attack: AttackKind },
        Dodge { player: u8, piece: PieceId },
        Tripped { player: u8, piece: PieceId },
        Hurt { player: u8, piece: PieceId, balance: u8 },
        Down { player: u8 },
        SwingStart { player: u8, action: Action, centre: f32 },
        Jump { player: u8 },
        Roll { player: u8 },
        Land { player: u8 },
        Ping { player: u8 },
    }
    pub struct Body;
    #[derive(Clone, Copy)]
    pub struct Ground {
        pub place: Place,
        pub fallen: u8,
    }
    pub mod geom {
        use super::*;
        pub fn collide_on(_: Ground, at: Vec2, _: f32, _: bool, _: bool) -> Vec2 {
            at
        }
        pub fn turn_towards(_: f32, y: f32, _: f32) -> f32 {
            y
        }
    }
    fn yaw_of(p: Vec2) -> f32 {
        p.y.atan2(p.x)
    }
    fn wrap(x: f32) -> f32 {
        use std::f32::consts::PI;
        (x + PI).rem_euclid(2. * PI) - PI
    }
    fn dir(t: f32) -> Vec2 {
        Vec2::new(t.cos(), t.sin())
    }
    fn left(t: f32) -> Vec2 {
        Vec2::new(-t.sin(), t.cos())
    }
    #[derive(Clone, Copy)]
    pub enum Footprint {
        Circle { radius: f32 },
        Arc { radius: f32, half_angle: f32 },
        Lane { length: f32, half_width: f32 },
    }
    include!(".build/sam.inc");
    include!(".build/hit.inc");
    include!("arena.rs");
    pub fn clears(s: &Samurai, attack: AttackKind, band: Band, place: Place) -> bool {
        include!(".build/clear.inc")
    }
    pub fn wind_ticks(attack: AttackKind, extra: u32) -> u32 {
        let base = match attack {
            AttackKind::AnkleGrab => ANKLE_GRAB.wind,
            AttackKind::Trip => TRIP.wind,
            _ => unreachable!(),
        };
        let mut t = 0.;
        for tick in 1..100 {
            t += DT;
            if has_wound_up(t, base + extra as f32 * DT) {
                return tick;
            }
        }
        unreachable!()
    }
    pub fn standing() -> Samurai {
        Samurai {
            pos: Vec2::new(0.5, 0.),
            y: 0.,
            vel: Vec2::ZERO,
            vy: 0.,
            yaw: 0.,
            stance: Stance::Free,
            balance: 3,
            shield: 0.,
            rescue: 0.,
            last_action_num: 0,
            buffered: None,
            connected: true,
        }
    }
    pub fn advance(s: &mut Samurai, input: PlayerInput, seat: u8) -> bool {
        advance_traced(s, input, seat).1
    }
    pub fn advance_traced(s: &mut Samurai, input: PlayerInput, seat: u8) -> (bool, bool) {
        let mut events = vec![];
        let mut choice = false;
        step(
            &mut choice,
            s,
            &input,
            Ground {
                place: Place::Fair,
                fallen: 0,
            },
            &mut [],
            &mut events,
            seat,
        );
        (
            choice,
            events
                .iter()
                .any(|e| matches!(*e, Event::Jump { player } if player == seat)),
        )
    }
}
mod cases;
