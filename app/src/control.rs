//! From what the thumbs did on screen to what happens in the world.
//!
//! The stick is screen-relative and turned into a ground direction with the camera's heading. A swipe's left and
//! right mean what the player sees, so both are mirrored while the hero faces the camera.

use glam::{Vec2, Vec3};
use sev_sim::{Action, PlayerInput, Swing};

/// The camera's heading on the ground (x, z). North, the starting view, if it looks straight down.
pub fn ground_forward(eye: Vec3, target: Vec3) -> Vec2 {
    let f = Vec2::new(target.x - eye.x, target.z - eye.z);
    if f.length_squared() < 1e-6 {
        Vec2::new(0.0, -1.0)
    } else {
        f.normalize()
    }
}

/// Screen direction (x right, y down) to ground direction (x, z) for a camera heading `forward`.
pub fn screen_to_ground(stick: Vec2, forward: Vec2) -> Vec2 {
    let right = Vec2::new(-forward.y, forward.x);
    right * stick.x - forward * stick.y
}

pub fn mirrored(action: Action) -> Action {
    match action {
        Action::Slash(s) => Action::Slash(match s {
            Swing::Left => Swing::Right,
            Swing::Right => Swing::Left,
            Swing::UpLeft => Swing::UpRight,
            Swing::UpRight => Swing::UpLeft,
            Swing::DownLeft => Swing::DownRight,
            Swing::DownRight => Swing::DownLeft,
        }),
        // Seen from above, clockwise is clockwise whichever way the hero faces.
        other => other,
    }
}

/// Turns stick and strokes into [`PlayerInput`]s.
#[derive(Default)]
pub struct Control {
    /// The hero is facing the camera (with hysteresis), so left and right are swapped.
    pub mirror: bool,
    /// The stick direction and camera heading latched when the thumb last moved: a steady thumb keeps a steady
    /// world direction while the camera swings round, so the hero does not run in circles.
    anchor: Option<(Vec2, Vec2)>,
    queue: std::collections::VecDeque<Action>,
}

impl Control {
    /// Update the facing test from the hero's visible yaw.
    pub fn observe(&mut self, hero_yaw: f32, forward: Vec2) {
        let facing = Vec2::new(hero_yaw.sin(), hero_yaw.cos());
        let d = facing.dot(forward);
        if d < -0.3 {
            self.mirror = true;
        } else if d > 0.3 {
            self.mirror = false;
        }
    }

    /// Queue an action as the player drew it.
    pub fn draw(&mut self, action: Action) {
        if self.queue.len() < 4 {
            let a = if self.mirror {
                mirrored(action)
            } else {
                action
            };
            self.queue.push_back(a);
        }
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.anchor = None;
    }

    pub fn movement(&mut self, stick: Vec2, forward: Vec2) -> Vec2 {
        if stick.length_squared() < 1e-6 {
            self.anchor = None;
            return Vec2::ZERO;
        }
        let dir = stick.normalize();
        let heading = match self.anchor {
            Some((d, f)) if d.angle_to(dir).abs() < 0.14 => f,
            _ => {
                self.anchor = Some((dir, forward));
                forward
            }
        };
        screen_to_ground(stick, heading).clamp_length_max(1.0)
    }

    /// The input for this frame; one queued action goes out per call. `action_num` is left to the session.
    pub fn input(&mut self, stick: Vec2, forward: Vec2) -> PlayerInput {
        PlayerInput {
            mv: self.movement(stick, forward),
            action: self.queue.pop_front(),
            action_num: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORTH: Vec2 = Vec2::new(0.0, -1.0);

    #[test]
    fn stick_is_screen_relative() {
        assert!(
            (screen_to_ground(Vec2::new(1.0, 0.0), NORTH) - Vec2::new(1.0, 0.0)).length() < 1e-6,
            "right is east"
        );
        assert!(
            (screen_to_ground(Vec2::new(0.0, -1.0), NORTH) - NORTH).length() < 1e-6,
            "up is north"
        );
        let east = Vec2::new(1.0, 0.0);
        assert!(
            (screen_to_ground(Vec2::new(1.0, 0.0), east) - Vec2::new(0.0, 1.0)).length() < 1e-6
        );
    }

    #[test]
    fn swipes_mirror_when_facing_the_camera_with_hysteresis() {
        let mut c = Control::default();
        // Yaw pi faces -Z, away from a camera looking north.
        c.observe(std::f32::consts::PI, NORTH);
        c.draw(Action::Slash(Swing::Left));
        assert_eq!(
            c.input(Vec2::ZERO, NORTH).action,
            Some(Action::Slash(Swing::Left))
        );
        c.observe(0.0, NORTH);
        c.draw(Action::Slash(Swing::UpLeft));
        c.draw(Action::Spin { clockwise: true });
        assert_eq!(
            c.input(Vec2::ZERO, NORTH).action,
            Some(Action::Slash(Swing::UpRight))
        );
        assert_eq!(
            c.input(Vec2::ZERO, NORTH).action,
            Some(Action::Spin { clockwise: true })
        );
        // Side on: keeps the last choice.
        c.observe(std::f32::consts::FRAC_PI_2, NORTH);
        assert!(c.mirror);
    }

    #[test]
    fn a_steady_thumb_holds_its_heading_while_the_camera_turns() {
        let mut c = Control::default();
        let a = c.movement(Vec2::new(0.0, 1.0), NORTH);
        let b = c.movement(Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0));
        assert_eq!(a, b);
        let d = c.movement(Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.0));
        assert!((d - Vec2::new(0.0, 1.0)).length() < 1e-5);
    }
}
