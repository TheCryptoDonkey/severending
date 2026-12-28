//! Scripted players for unattended runs. A night is played by the capable one the rules are tested with. The measuring
//! scenes keep the simple one below, so that their numbers can be compared: it keeps moving round the square, cuts what
//! comes close, hops and rolls away from wind-ups and goes to help a fallen partner.

use glam::Vec2;
use sev_net::{Phase, View};
use sev_sim::{attack_shape, Action, Band, Mind, PlayerInput, Scenario, Stance, Swing};

#[derive(Default)]
pub struct Bot {
    wait: f32,
    turn: u32,
    /// The capable player, new for every run, and the seed of that run.
    able: Option<(u64, sev_sim::bot::Bot)>,
}

impl Bot {
    pub fn input(&mut self, view: &View, dt: f32) -> PlayerInput {
        let mut out = PlayerInput::default();
        let me = view.me as usize;
        let Some(s) = view.world.players.get(me) else {
            return out;
        };
        if view.phase != Phase::Playing {
            return out;
        }
        if matches!(
            view.config.scenario,
            Scenario::Night | Scenario::Run | Scenario::Tryout
        ) {
            let seed = view.config.seed;
            if self.able.as_ref().is_none_or(|a| a.0 != seed) {
                self.able = Some((seed, sev_sim::bot::Bot::new(me, seed ^ me as u64, 20)));
            }
            return self.able.as_mut().map_or(out, |a| a.1.input(&view.world));
        }
        self.wait -= dt;
        // Circle the middle of the fair, leaning away from anything near.
        let r = s.pos.length().max(0.1);
        let mut mv = Vec2::new(-s.pos.y, s.pos.x) / r * 0.8 - s.pos / r * ((r - 7.0) * 0.15);
        let mut near = 0;
        let mut ahead = None;
        let mut threat = None;
        for p in &view.world.pieces {
            let d = p.pos - s.pos;
            let len = d.length();
            if len < 4.0 {
                mv -= d / len.max(0.2) * (1.0 - len / 4.0);
            }
            if len < 2.8 {
                near += 1;
                ahead = Some(d);
            }
            if let Mind::WindUp { attack, t, total } = p.mind {
                if len < 2.6 && total - t < 0.25 {
                    threat = Some(attack_shape(attack, p.kind).0);
                }
            }
        }
        if let Some(friend) = view
            .world
            .players
            .iter()
            .enumerate()
            .find(|(i, p)| *i != me && matches!(p.stance, Stance::Down { .. }))
        {
            let d = friend.1.pos - s.pos;
            if d.length() > 2.0 {
                mv = d.normalize() * 1.0;
            } else {
                mv = Vec2::ZERO;
            }
        }
        out.mv = mv.clamp_length_max(1.0);
        if self.wait <= 0.0 {
            out.action = if matches!(s.stance, Stance::Down { .. }) {
                Some(Action::Ping)
            } else if let Some(band) = threat {
                match band {
                    Band::Low => Some(Action::Jump),
                    Band::High => Some(Action::Roll),
                    Band::All => None,
                }
            } else if near >= 3 {
                Some(Action::Spin {
                    clockwise: self.turn.is_multiple_of(2),
                })
            } else {
                ahead.map(|_| {
                    Action::Slash(
                        [Swing::Left, Swing::Right, Swing::UpLeft, Swing::DownRight]
                            [self.turn as usize % 4],
                    )
                })
            };
            if out.action.is_some() {
                self.turn += 1;
                self.wait = if near >= 3 { 0.9 } else { 0.45 };
            }
        }
        out
    }
}
