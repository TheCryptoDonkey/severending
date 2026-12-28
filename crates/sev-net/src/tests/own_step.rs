//! The own samurai of whoever joined, as it is drawn on their phone when the host has it somewhere else: it goes there, by no more than so much in a
//! picture, round the walls and over what lies low. Only what the game itself puts elsewhere is there at once.

use super::net::*;
use crate::Carrier;
use glam::{vec2, Vec2};
use sev_sim::geom::is_free;
use sev_sim::tune::{ROLL_SPEED, SAMURAI_RADIUS};
use sev_sim::{Action, Arena, Mind, Place, RunConfig, Samurai, Scenario, Sim, ZombieKind};
use std::cell::Cell;

/// In one picture, in metres.
const STEP: f32 = 0.25;

/// Where the own samurai is drawn in each picture, and how high.
type Way = Vec<(Vec2, f32)>;

fn look(duo: &mut Duo, seconds: f64) -> Way {
    let mut way = Way::new();
    for _ in 0..(seconds * 1000.0) as u64 {
        duo.pass(0.001);
        let s = &duo.guest.world().players[1];
        // The same place twice is the same picture, or one of somebody who stands.
        if way.last().is_none_or(|l| *l != (s.pos, s.y)) {
            way.push((s.pos, s.y));
        }
    }
    way
}

fn longest(way: &Way) -> f32 {
    let steps = way.windows(2).map(|w| w[0].0.distance(w[1].0));
    steps.fold(0.0, f32::max)
}

/// The samurai of whoever joined stands somewhere, and the host moves it.
fn moved(place: Place, from: Vec2, by: Vec2, fell: Option<(u32, u8)>, carrier: Carrier) -> Way {
    script(|s| {
        *s = Script {
            harmless: true,
            place_guest: Some(from),
            moved: Some((300, by)),
            fell_at: fell,
            ..Default::default()
        }
    });
    let weather = match carrier {
        Carrier::Wifi => CALM,
        Carrier::Bluetooth => RADIO,
    };
    let wanted = RunConfig {
        place,
        ..config(Scenario::Quiet)
    };
    let mut duo = Duo::new(5, weather, carrier, wanted);
    (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
    duo.play();
    let way = look(&mut duo, 7.0);
    let (first, last) = (way[0].0, way[way.len() - 1].0);
    let pictures = way.len() - 1;
    println!(
        "{place:?}, {carrier:?}: from {first:.2} to {last:.2} in {pictures} pictures, {:.3} m in one at the most",
        longest(&way)
    );
    assert!(first.distance(from) < 0.02, "it stands at {first}");
    assert!(last.distance(from + by) < 0.02, "it is left at {last}");
    way
}

#[test]
fn whoever_is_moved_far_goes_there_in_so_many_pictures_and_no_more() {
    for far in [1.4, 2.2, 4.66] {
        for carrier in [Carrier::Wifi, Carrier::Bluetooth] {
            let way = moved(Place::Bath, vec2(-2.0, 7.0), vec2(far, 0.0), None, carrier);
            assert!(longest(&way) < STEP + 1e-3, "{} m", longest(&way));
            // A picture of the phone's may be a little shorter than a sixtieth of a second.
            let most = (far / STEP).ceil() as usize + 2;
            assert!(way.len() - 1 <= most, "{} for {most}", way.len() - 1);
        }
    }
}

#[test]
fn it_goes_round_a_wall_and_never_through_it() {
    let arena = Arena::of(Place::Snow);
    // Past the end of the tower's wall, and from one side of it to the other in the middle.
    for (from, by) in [
        (vec2(-3.0, 2.2), vec2(1.9, 0.0)),
        (vec2(-3.0, 1.0), vec2(1.7, 0.5)),
        (vec2(-12.6, -9.4), vec2(-0.8, 4.8)),
    ] {
        let way = moved(Place::Snow, from, by, None, Carrier::Bluetooth);
        assert!(longest(&way) < STEP + 1e-3, "{} m", longest(&way));
        for w in way.windows(2) {
            for k in 0..=8 {
                let at = w[0].0.lerp(w[1].0, k as f32 / 8.0);
                assert!(is_free(arena, at, SAMURAI_RADIUS * 0.6), "drawn at {at}");
            }
        }
    }
}

#[test]
fn it_goes_over_a_stall_that_lies_there_and_not_through_it() {
    let (min, max) = (vec2(-2.8, -7.0), vec2(2.8, -6.1));
    let bell = Arena::fair().stalls.iter().position(|s| s.min == min);
    let bell = 1 << bell.expect("the bell stall");
    let (from, by) = (vec2(0.0, -5.6), vec2(0.0, -2.0));
    let way = moved(Place::Fair, from, by, Some((120, bell)), Carrier::Bluetooth);
    assert!(longest(&way) < STEP + 1e-3, "{} m", longest(&way));
    let over = |at: &Vec2| at.cmpgt(min).all() && at.cmplt(max).all();
    let inside: Vec<_> = way.iter().filter(|(at, _)| over(at)).collect();
    println!("over it: {inside:.2?}");
    assert!(inside.len() > 1 && inside.iter().all(|(_, y)| *y > 0.35));
    assert!(way[way.len() - 1].1 < 1e-3, "it is down again");
}

// ------------------------------------------------------------------------------------------------------------------------- a roll at a Rammer

thread_local! {
    /// How far beside the way of the samurai the middle of the Rammer is.
    static BESIDE: Cell<f32> = const { Cell::new(0.0) };
    static ROLLS: Cell<bool> = const { Cell::new(false) };
}

const RAMMER: Vec2 = vec2(0.0, 9.0);

/// A Rammer that stands there, and the samurai of whoever joined two metres in front of it until it rolls.
fn stage(sim: &mut Sim) {
    let there = |p: &sev_sim::Piece| p.kind == ZombieKind::Rammer;
    if !sim.world().pieces.iter().any(there) {
        sim.world_mut().pieces.clear();
        sim.spawn_zombie(ZombieKind::Rammer, RAMMER, 0.0);
    }
    let w = sim.world_mut();
    let p = &mut w.pieces[0];
    p.pos = RAMMER + vec2(0.0, BESIDE.get());
    (p.vel, p.mind) = (Vec2::ZERO, Mind::Recover { t: 0.0, total: 9.0 });
    w.players[0].pos = vec2(-8.0, 7.0);
    w.players.iter_mut().for_each(|s| s.shield = 1.0);
    if !ROLLS.get() {
        let was = &w.players[1];
        let mut me = Samurai::at(RAMMER - vec2(2.0, 0.0));
        (me.last_action_num, me.connected, me.shield) = (was.last_action_num, was.connected, 1.0);
        w.players[1] = me;
    }
}

#[test]
fn a_roll_that_goes_round_somebody_on_the_other_side_is_put_right_without_a_jump() {
    let (mut most, mut furthest, mut put_right) = (0.0f32, 0.0f32, 0);
    // The later the word comes, the further apart the two are by then.
    let slow = Weather {
        latency: 0.06,
        ..RADIO
    };
    for (k, (weather, carrier)) in (-45..=45).flat_map(|k| {
        let both = [(RADIO, Carrier::Bluetooth), (slow, Carrier::Bluetooth)];
        both.map(|link| (k, link))
    }) {
        BESIDE.set(k as f32 * 0.001);
        ROLLS.set(false);
        script(|s| {
            *s = Script {
                stage: Some(stage),
                ..Default::default()
            }
        });
        let wanted = RunConfig {
            place: Place::Bath,
            ..config(Scenario::Quiet)
        };
        let mut duo = Duo::new(5, weather, carrier, wanted);
        (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
        duo.play();
        duo.pass(1.0);
        // Before the roll itself has come to the host: nobody is held there any more.
        ROLLS.set(true);
        duo.guest.thumb.hold = Some(Vec2::X);
        duo.guest.thumb.tap = Some(Action::Roll);
        let mut seen = duo.guest.world().players[1].pos;
        let mut right = duo.guest.session.guest_for_tests().predictor.put_right;
        let (mut step, mut hidden) = (0.0f32, 0.0f32);
        for _ in 0..900 {
            duo.pass(0.001);
            let at = duo.guest.world().players[1].pos;
            let p = &duo.guest.session.guest_for_tests().predictor;
            let by = p.put_right - std::mem::replace(&mut right, p.put_right);
            step = step.max(by.length());
            hidden = hidden.max(p.hides()).max(by.length());
            let went = at.distance(std::mem::replace(&mut seen, at));
            assert!(
                went < STEP + ROLL_SPEED * 2.0 / 60.0 + 1e-3 || step > STEP,
                "{went} m"
            );
        }
        if hidden > 0.3 {
            put_right += 1;
            println!("{k} mm beside its middle, {:.0} ms: put right by {hidden:.2} m, {step:.3} m in a picture at the most", weather.latency * 1000.0);
        }
        (most, furthest) = (most.max(step), furthest.max(hidden));
    }
    println!("{put_right} of 182 put right by over 0.3 m");
    assert!(furthest > 1.0, "both go round it alike: {furthest} m");
    assert!(most < STEP + 1e-3, "{most} m in one picture");
}
