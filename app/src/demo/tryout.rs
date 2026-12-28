//! Posed moments of the Try-out: loose legs, crooked ways and what follows them.

use super::piece;
use crate::settings::guest_name;
use glam::{vec2, Vec2};
use sev_net::{Guest, Phase, Seat, View};
use sev_sim::*;

fn loose(id: u32, kind: ZombieKind, parts: Parts, x: f32, z: f32, yaw: f32, mind: Mind) -> Piece {
    let mut p = piece(id, kind, x, z, yaw);
    (p.parts, p.shape, p.mind) = (parts, cut::shape_of(parts), mind);
    p
}

/// A pair or a single leg on a crooked way: `run` metres of it behind it, or still winding up.
fn crooked(id: u32, world: &World, parts: Parts, at: Vec2, aim: f32, run: Option<f32>) -> Piece {
    let (attack, times) = if parts == Parts::LEGS {
        (AttackKind::LegCharge, tune::CROOKED_CHARGE)
    } else {
        (AttackKind::Hop, tune::HOP)
    };
    let mut p = piece(id, ZombieKind::Sprinter, at.x, at.y, aim);
    (p.parts, p.shape) = (parts, cut::shape_of(parts));
    (p.timer, p.timer2) = (at.x, at.y);
    p.mind = Mind::WindUp {
        attack,
        t: times.wind * 0.7,
        total: times.wind,
    };
    if let Some(run) = run {
        let radius = cut::radius_of(p.shape);
        let way = charge_path(world.ground(), at, aim, times.travel, radius);
        (p.pos, p.yaw) = way.at(run);
        p.mind = Mind::Strike {
            attack,
            t: run / times.travel * times.active,
            total: times.active,
        };
    }
    p
}

pub fn view(screen: &str) -> Option<View> {
    let phase = match screen {
        "tryout-results" => Phase::Results,
        "tryout-hud" | "tryout-legs" | "tryout-lines-2" | "tryout-lines-3" | "tryout-lines-4" => {
            Phase::Playing
        }
        _ => return None,
    };
    let config = RunConfig {
        seed: 3,
        players: 1,
        scenario: Scenario::Tryout,
        ..RunConfig::default()
    };
    let mut world = Sim::new(config).world().clone();
    world.players[0] = Samurai::at(Vec2::new(0.0, 1.0));
    world.players[0].balance = 2;
    world.score = Score {
        ticks: 107 * TICK_HZ,
        passages: 2,
    };
    use ZombieKind::{Shuffler, Sprinter};
    let hop = AttackKind::Hop;
    let (left, right) = (Parts::LEG_L, Parts::LEG_R);
    let wind = Mind::WindUp {
        attack: hop,
        t: 0.75,
        total: tune::HOP.wind,
    };
    let arm = Parts::ARM_R.with(Parts::PALM_R).with(Parts::FINGERS_R);
    match screen {
        // Both kinds, in every state there is, with an arm and somebody whole to compare them with.
        "tryout-legs" => {
            world.offer = None;
            let trip = Mind::WindUp {
                attack: AttackKind::Trip,
                t: 0.5,
                total: tune::LEG_TRIP.wind,
            };
            let fell = Mind::Tripped { t: 0.8, total: 1.2 };
            let lies = Mind::Recover {
                t: 1.0,
                total: tune::HOP.recover,
            };
            world.pieces = vec![
                loose(1, Shuffler, left, -4.6, -1.6, 0.5, Mind::Roam),
                loose(2, Shuffler, right, -3.2, -1.6, 0.2, Mind::Roam),
                loose(3, Shuffler, left, -1.8, -1.6, 0.0, trip),
                loose(4, Shuffler, right, -4.0, 1.0, 0.4, fell),
                loose(5, Sprinter, left, 1.2, -1.6, -0.2, Mind::Roam),
                loose(6, Sprinter, right, 2.6, -1.6, -0.3, Mind::Roam),
                loose(8, Sprinter, left, 4.2, 1.2, -0.8, lies),
                loose(9, Shuffler, arm, -2.0, 1.6, 0.6, Mind::Roam),
                loose(10, Sprinter, arm, 2.2, 2.0, -0.6, Mind::Roam),
                loose(11, Shuffler, Parts::LEGS, -3.0, -4.6, 0.2, Mind::Roam),
                piece(12, Shuffler, -5.2, -4.4, 0.3),
                piece(13, Sprinter, 4.6, -4.6, -0.4),
            ];
            let mut crouched = crooked(7, &world, right, vec2(4.4, -1.8), -1.9, None);
            crouched.mind = wind;
            world.pieces.push(crouched);
            let flying = crooked(14, &world, left, vec2(-1.0, -4.2), 1.2, Some(2.0));
            world.pieces.push(flying);
        }
        "tryout-lines-2" | "tryout-lines-3" | "tryout-lines-4" => {
            world.offer = None;
            let legs = Parts::LEGS;
            // All after a samurai with the pond's fence behind it.
            world.players[0] = Samurai::at(vec2(3.8, -2.5));
            let ways = [
                crooked(1, &world, legs, vec2(-2.3, 1.0), 2.09, None),
                crooked(2, &world, right, vec2(5.0, -5.0), 0.79, None),
                crooked(3, &world, legs, vec2(0.4, -3.4), 1.31, Some(2.0)),
                crooked(4, &world, legs, vec2(4.7, 0.9), -2.88, None),
            ];
            let n = screen.as_bytes()[screen.len() - 1] - b'0';
            world.pieces = ways[..n as usize].to_vec();
            world.pieces.push(piece(20, Shuffler, 1.6, -5.4, 0.9));
        }
        _ => {
            world.pieces = vec![
                piece(1, Shuffler, 3.0, -1.5, -0.9),
                loose(2, Shuffler, right, -2.2, 0.6, 1.4, Mind::Roam),
                loose(3, Sprinter, left, -3.4, -2.4, 0.9, wind),
                piece(4, Shuffler, -2.0, 4.5, 2.6),
            ];
            (world.pieces[2].timer, world.pieces[2].timer2) = (-3.4, -2.4);
        }
    }
    if screen == "tryout-results" {
        world.players[0].balance = 0;
        world.players[0].stance = Stance::Down { t: 1.0 };
        world.over = Some(End::Fell(FinalBlow {
            player: 0,
            kind: Sprinter,
            shape: Shape::Legs,
            attack: AttackKind::LegCharge,
        }));
    }
    let guest = Guest {
        name: guest_name(2, 0),
        crest: 1,
    };
    Some(View {
        world,
        config,
        seats: vec![Seat {
            guest,
            ready: true,
            connected: true,
            gone: false,
        }],
        me: 0,
        phase,
        rtt_ms: None,
        partner_left: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_posed_ways_begin_on_open_floor_and_bounce() {
        for (screen, lines) in [
            ("tryout-lines-2", 2),
            ("tryout-lines-3", 3),
            ("tryout-lines-4", 4),
        ] {
            let world = view(screen).expect("a posed view").world;
            let ways: Vec<_> = world
                .pieces
                .iter()
                .filter_map(|p| charge_of(p, world.ground()))
                .collect();
            assert_eq!(ways.len(), lines, "{screen}");
            for way in ways {
                let points = way.path.points();
                assert!(points.len() > 2, "{screen}: {points:?} does not bounce");
                let first = points[0].distance(points[1]);
                assert!(first > 1.0, "{screen}: {points:?} begins at a wall");
            }
        }
    }
}
