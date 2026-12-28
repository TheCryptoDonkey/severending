//! One samurai's movement and stance. Pure, so that a guest can predict itself with it.

use crate::arena::Ground;
use crate::bodies::{push_through, Body};
use crate::geom::{self, dir, yaw_of};
use crate::tune::*;
use crate::types::*;
use glam::Vec2;

/// Full length of a stance that ends by itself.
pub fn stance_length(s: &Stance, place: Place) -> Option<f32> {
    match s {
        Stance::Free | Stance::Down { .. } | Stance::Away { .. } => None,
        Stance::Slash { .. } => Some(SLASH_STARTUP + SLASH_ACTIVE + SLASH_RECOVERY),
        Stance::Spin { .. } => Some(SPIN_STARTUP + SPIN_ACTIVE + SPIN_RECOVERY),
        Stance::Jump { .. } => Some(JUMP_AIR + JUMP_RECOVERY),
        Stance::Roll { .. } => Some(roll_time(place) + roll_slide(place) + ROLL_RECOVERY),
        Stance::Stumble { .. } => Some(STUMBLE_TIME),
        Stance::Rising { .. } => Some(RISE_TIME),
    }
}

fn stance_time(s: &mut Stance) -> Option<&mut f32> {
    match s {
        Stance::Free => None,
        Stance::Slash { t, .. }
        | Stance::Spin { t, .. }
        | Stance::Jump { t }
        | Stance::Roll { t, .. }
        | Stance::Stumble { t }
        | Stance::Down { t }
        | Stance::Rising { t }
        | Stance::Away { t } => Some(t),
    }
}

fn start_action(s: &mut Samurai, action: Action, mv: Vec2, events: &mut Vec<Event>, player: u8) {
    let moving = mv.length_squared() > 0.01;
    let heading = if moving {
        yaw_of(mv)
    } else if s.vel.length_squared() > 0.25 {
        yaw_of(s.vel)
    } else {
        s.yaw
    };
    match action {
        Action::Slash(swing) => {
            s.stance = Stance::Slash { swing, t: 0.0, centre: heading };
            events.push(Event::SwingStart { player, action, centre: heading });
        }
        Action::Spin { clockwise } => {
            s.stance = Stance::Spin { clockwise, t: 0.0, start: s.yaw };
            events.push(Event::SwingStart { player, action, centre: s.yaw });
        }
        Action::Jump => {
            s.stance = Stance::Jump { t: 0.0 };
            // A jump keeps the heading the thumb is giving it.
            if moving {
                s.vel = mv.normalize() * s.vel.length().max(mv.length() * RUN_SPEED);
            }
            events.push(Event::Jump { player });
        }
        Action::Roll => {
            s.stance = Stance::Roll { t: 0.0, yaw: heading };
            s.vel = dir(heading) * ROLL_SPEED;
            events.push(Event::Roll { player });
        }
        Action::Ping => {}
    }
}

/// How fast a roll still is: it loses speed by whole parts, one for each it has shouldered aside, and nothing else slows it.
fn roll_speed(vel: Vec2) -> f32 {
    let lost = ((1.0 - vel.length() / ROLL_SPEED) / ROLL_LOSES).round();
    if (1.0..=(1.0 - ROLL_LEAST) / ROLL_LOSES).contains(&lost) {
        ROLL_SPEED * (1.0 - lost * ROLL_LOSES)
    } else {
        ROLL_SPEED
    }
}

pub(crate) fn step(s: &mut Samurai, input: &PlayerInput, ground: Ground, bodies: &mut [Body], events: &mut Vec<Event>, player: u8) {
    // Action numbers are consumed the first time they are seen, whatever becomes of the action.
    let mut fresh = None;
    if let Some(a) = input.action {
        if input.action_num > s.last_action_num {
            s.last_action_num = input.action_num;
            fresh = Some(a);
        }
    }
    if !s.connected {
        s.vel = Vec2::ZERO;
        s.buffered = None;
        s.y = 0.0;
        s.vy = 0.0;
        if !matches!(s.stance, Stance::Down { .. } | Stance::Away { .. }) {
            s.stance = Stance::Free;
        }
        if ground.fallen != 0 {
            s.pos = geom::collide_on(ground, s.pos, SAMURAI_RADIUS, false, true);
        }
        return;
    }
    s.shield = (s.shield - DT).max(0.0);
    let mv = if input.mv.is_finite() { input.mv.clamp_length_max(1.0) } else { Vec2::ZERO };

    // Advance the current stance.
    let length = stance_length(&s.stance, ground.place);
    if let Some(t) = stance_time(&mut s.stance) {
        let before = *t;
        *t += DT;
        let now = *t;
        if matches!(s.stance, Stance::Jump { .. }) && before < JUMP_AIR && now >= JUMP_AIR {
            events.push(Event::Land { player });
        }
        if length.is_some_and(|l| now >= l - 1e-4) {
            s.stance = Stance::Free;
        }
    }

    // Actions.
    if let Stance::Down { .. } = s.stance {
        s.buffered = None;
        if fresh.is_some() {
            events.push(Event::Ping { player });
        }
    } else {
        match (s.stance, fresh) {
            (Stance::Free, Some(a)) => {
                s.buffered = None;
                start_action(s, a, mv, events, player);
            }
            (Stance::Free, None) => {
                if let Some(a) = s.buffered.take() {
                    start_action(s, a, mv, events, player);
                }
            }
            (_, Some(a)) if a != Action::Ping => {
                let mut copy = s.stance;
                let left = stance_length(&s.stance, ground.place).unwrap_or(0.0) - stance_time(&mut copy).map_or(0.0, |t| *t);
                if left <= BUFFER_WINDOW + 1e-4 && s.buffered.is_none() {
                    s.buffered = Some(a);
                }
            }
            _ => {}
        }
    }

    // Horizontal movement.
    let wish = mv.length();
    let (roll, slide) = (roll_time(ground.place), roll_slide(ground.place));
    if let Stance::Roll { t, yaw } = &mut s.stance {
        // Sliding on a wet floor, there is only so much to be done about the way it goes.
        if *t >= roll && *t < roll + slide && wish > 0.01 {
            *yaw = geom::turn_towards(*yaw, yaw_of(mv), TURN_RATE * WET_STEER * DT);
        }
    }
    // How fast they would go with nobody in the way.
    let mut full = 0.0;
    let rolls = matches!(s.stance, Stance::Roll { t, .. } if t < roll + slide);
    match s.stance {
        Stance::Stumble { .. } => s.vel *= (-6.0 * DT).exp(),
        Stance::Down { .. } => s.vel = mv * CRAWL_SPEED,
        Stance::Roll { t, yaw } if t < roll + slide => s.vel = dir(yaw) * roll_speed(s.vel),
        Stance::Jump { t } if t < JUMP_AIR => {}
        _ => {
            let mul = if matches!(s.stance, Stance::Slash { .. } | Stance::Spin { .. }) { SWING_SPEED_MUL } else { 1.0 };
            let top = RUN_SPEED * mul;
            let rate = RUN_SPEED / ACCEL_TIME * DT;
            let speed = s.vel.length();
            let want = wish * top;
            full = want;
            let next = if speed < want { (speed + rate).min(want) } else { (speed - rate).max(want) };
            let heading = if wish > 0.01 { mv / wish } else { s.vel.normalize_or_zero() };
            s.vel = heading * next;
        }
    }

    // Height.
    match s.stance {
        Stance::Jump { t } if t < JUMP_AIR => {
            let u = t / JUMP_AIR;
            s.y = 4.0 * JUMP_PEAK * u * (1.0 - u);
            s.vy = 4.0 * JUMP_PEAK * (1.0 - 2.0 * u) / JUMP_AIR;
        }
        _ => {
            s.y = (s.y - 8.0 * DT).max(0.0);
            s.vy = 0.0;
        }
    }

    let arena = ground.arena;
    // Collision. Barriers and fallen stalls are solid unless well off the ground.
    let prev = s.pos;
    let target = s.pos + s.vel * DT;
    let solid_barriers = s.y <= BARRIER_CLEAR_Y;
    let went = push_through(s, (full, rolls), ground, bodies, events, player);
    s.pos = went.to;
    if rolls {
        for _ in 0..went.shouldered {
            s.vel *= 1.0 - ROLL_LOSES * ROLL_SPEED / s.vel.length();
            s.vel = s.vel.clamp_length_min(ROLL_LEAST * ROLL_SPEED);
        }
    } else if !matches!(s.stance, Stance::Jump { t } if t < JUMP_AIR) && !matches!(s.stance, Stance::Stumble { .. }) {
        // Whoever flies or is thrown goes on once there is nobody in the way.
        s.vel = went.vel;
    }
    if solid_barriers && s.vel != Vec2::ZERO {
        if let Some((i, b)) = geom::barrier_near(arena, s.pos, 0.01) {
            let pushed = geom::rect_distance(target, b.min, b.max) < SAMURAI_RADIUS;
            if pushed && geom::rect_distance(prev, b.min, b.max) > SAMURAI_RADIUS + 0.02 {
                events.push(Event::Snag { player, barrier: i as u8 });
            }
        }
    }

    // Visible facing.
    let face = match s.stance {
        Stance::Slash { centre, .. } => Some(centre),
        Stance::Roll { yaw, .. } => Some(yaw),
        Stance::Spin { .. } | Stance::Stumble { .. } => None,
        _ => (s.vel.length_squared() > 0.01).then(|| yaw_of(s.vel)),
    };
    if let Some(f) = face {
        s.yaw = geom::turn_towards(s.yaw, f, TURN_RATE * DT);
    }
}
