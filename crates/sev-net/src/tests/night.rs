//! A night between two phones: the same acts, stalls and ending on both.

use super::net::*;
use crate::{Carrier, Phase};
use glam::Vec2;
use sev_sim::tune::{ACTS, NIGHT_LENGTH, SAMURAI_RADIUS, STALL_DOWN, STALL_FALL};
use sev_sim::{lanterns, Action, Arena, End, Event, RunConfig, Scenario, Stall, World, TICK_HZ};

fn told(events: &[Event]) -> Vec<Event> {
    let shared = |e: &&Event| {
        matches!(
            e,
            Event::StallCut { .. }
                | Event::StallDown { .. }
                | Event::StallUp { .. }
                | Event::Act { .. }
                | Event::Rescued { .. }
                | Event::RunOver
        )
    };
    events.iter().filter(shared).copied().collect()
}

/// Everything the results screen is made of.
fn verdict(duo: &Duo) -> [(Option<End>, u32, u32, u8, u8, bool); 2] {
    [&duo.host, &duo.guest].map(|p| {
        let view = p.session.view();
        let w = &view.world;
        let end = (w.over, w.score.ticks, w.score.passages, w.rescues);
        (
            end.0,
            end.1,
            end.2,
            end.3,
            lanterns(w, &view.config),
            view.config.scenario == Scenario::Night,
        )
    })
}

/// Plays from `skip_to` until the bell.
fn until_the_bell(carrier: Carrier, weather: Weather, seed: u64, skip_to: u32) -> Duo {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            skip_to,
            // A rescue, so that there is something to agree on.
            knock_down_at: Some((skip_to + 5) * TICK_HZ),
            // And stalls that come down whether or not anybody hits a post.
            fell_at: Some(((skip_to + 8) * TICK_HZ, 0b1111)),
            ..Default::default()
        }
    });
    let config = RunConfig {
        seed,
        ..config(Scenario::Night)
    };
    let mut duo = Duo::new(seed, weather, carrier, config);
    duo.play();
    let left = NIGHT_LENGTH as f64 - skip_to as f64;
    assert!(
        duo.pass_until(left + 5.0, |d| d.both(|p| *p == Phase::Results)),
        "{:?} {:?}",
        duo.host.phase(),
        duo.guest.phase()
    );
    duo.pass(1.0);

    let [host, guest] = verdict(&duo);
    println!(
        "{carrier:?} from {skip_to} s: {host:?}, {} shared events",
        told(&duo.host.events).len()
    );
    assert_eq!(host, guest);
    assert_eq!(
        (host.0, host.1),
        (Some(End::Bell), NIGHT_LENGTH as u32 * TICK_HZ)
    );
    assert!(host.5);
    assert!(host.3 > 0, "nobody was rescued: not much of a test");
    assert!(duo
        .host
        .world()
        .stalls
        .iter()
        .zip(&duo.guest.world().stalls)
        .all(|(a, b)| { std::mem::discriminant(a) == std::mem::discriminant(b) }));
    // Everything once, in the same order.
    assert_eq!(told(&duo.host.events), told(&duo.guest.events));
    let over = |events: &[Event]| events.iter().filter(|e| **e == Event::RunOver).count();
    assert_eq!((over(&duo.host.events), over(&duo.guest.events)), (1, 1));
    duo
}

#[test]
fn a_whole_night_ends_the_same_on_both_phones() {
    for (carrier, weather) in [(Carrier::Wifi, CALM), (Carrier::Bluetooth, POOR)] {
        let duo = until_the_bell(carrier, weather, 300, 0);
        let acts: Vec<Event> = told(&duo.guest.events)
            .into_iter()
            .filter(|e| matches!(e, Event::Act { .. }))
            .collect();
        assert_eq!(acts, [Event::Act { act: 1 }, Event::Act { act: 2 }]);
        for kind in [
            Event::StallCut {
                player: 0,
                stall: 0,
            },
            Event::StallDown { stall: 0 },
            Event::StallUp { stall: 0 },
        ] {
            let same = |e: &Event| std::mem::discriminant(e) == std::mem::discriminant(&kind);
            assert!(told(&duo.guest.events).iter().any(same), "no {kind:?}");
        }
    }
}

#[test]
fn the_bell_rings_on_both_phones_in_any_weather() {
    for seed in seeds(400) {
        for (carrier, weather) in [
            (Carrier::Wifi, ROUGH),
            (Carrier::Wifi, POOR),
            (Carrier::Bluetooth, POOR),
        ] {
            until_the_bell(carrier, weather, seed, 270);
        }
    }
}

/// The link goes just before the bell and comes back, or goes on the bell itself: the night waits, and both hear the same end once.
#[test]
fn a_link_lost_around_the_bell_changes_nothing() {
    for (i, (carrier, before, gone)) in [
        (Carrier::Wifi, 1.5, 3.0),
        (Carrier::Wifi, 0.3, 0.4),
        (Carrier::Wifi, 0.02, 3.0),
        (Carrier::Wifi, 0.0, 3.0),
        (Carrier::Wifi, -0.05, 3.0),
        (Carrier::Bluetooth, 0.3, 3.0),
        (Carrier::Bluetooth, 0.0, 3.0),
        (Carrier::Bluetooth, -0.05, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        script(|s| {
            *s = Script {
                no_knockdowns: true,
                skip_to: NIGHT_LENGTH as u32 - 4,
                knock_down_at: Some((NIGHT_LENGTH as u32 - 3) * TICK_HZ),
                ..Default::default()
            }
        });
        let mut duo = Duo::new(600 + i as u64, ROUGH, carrier, config(Scenario::Night));
        duo.play();
        let bell = NIGHT_LENGTH as u32 * TICK_HZ;
        // On the host's clock; what is left over is time after it rang.
        let at = bell - (f64::max(before, 0.0) * TICK_HZ as f64) as u32;
        assert!(duo.pass_until(8.0, |d| d.host.world().score.ticks >= at));
        duo.pass(f64::max(-before, 0.0));
        if carrier == Carrier::Bluetooth {
            duo.wire.sever();
        }
        duo.wire.set_up(false);
        duo.pass(gone);
        duo.wire.set_up(true);
        assert!(
            duo.pass_until(15.0, |d| d.both(|p| *p == Phase::Results)),
            "{carrier:?} {before}: {:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        duo.pass(1.0);
        let [host, guest] = verdict(&duo);
        assert_eq!(host, guest, "{carrier:?} {before}");
        assert_eq!((host.0, host.1), (Some(End::Bell), bell));
        let over = |p: &Phone| p.events.iter().filter(|e| **e == Event::RunOver).count();
        assert_eq!(
            (over(&duo.host), over(&duo.guest)),
            (1, 1),
            "{carrier:?} {before}"
        );
    }
}

/// Again after a night: nothing of the old one is left on the guest.
#[test]
fn the_next_night_starts_clean() {
    let mut duo = until_the_bell(Carrier::Wifi, CALM, 500, 285);
    script(|s| (s.skip_to, s.knock_down_at, s.fell_at) = (0, None, None));
    duo.host.thumb.idle = true;
    duo.guest.thumb.idle = true;
    duo.host.session.play_again();
    duo.guest.session.play_again();
    assert!(duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)));
    duo.pass(1.0);
    for phone in [&duo.host, &duo.guest] {
        let w = phone.world();
        assert_eq!(
            (w.over, w.rescues, w.stalls),
            (None, 0, [Stall::default(); 4])
        );
        assert!(w.score.seconds() < 3);
    }
}

/// Both say "again" and the link goes before the countdown is heard: the next night still has an end.
#[test]
fn a_countdown_nobody_heard_does_not_swallow_the_next_end() {
    for gone in [1.7, 2.5, 4.0] {
        let mut duo = until_the_bell(Carrier::Wifi, CALM, 510, 285);
        script(|s| (s.skip_to, s.knock_down_at) = (NIGHT_LENGTH as u32 - 4, None));
        duo.guest.session.play_again();
        duo.pass(0.3);
        duo.host.session.play_again();
        duo.wire.set_up(false);
        duo.pass(gone);
        duo.wire.set_up(true);
        assert!(
            duo.pass_until(15.0, |d| d.both(|p| *p == Phase::Playing)),
            "{gone} s: {:?} {:?}",
            duo.host.phase(),
            duo.guest.phase()
        );
        assert!(duo.pass_until(12.0, |d| d.both(|p| *p == Phase::Results)));
        duo.pass(1.0);
        let over = |p: &Phone| p.events.iter().filter(|e| **e == Event::RunOver).count();
        assert_eq!((over(&duo.host), over(&duo.guest)), (2, 2), "{gone} s");
    }
}

/// The next night ends as audibly as the last, even for a guest that was busy all through the countdown.
#[test]
fn the_next_night_has_an_end_of_its_own() {
    for hitch in [false, true] {
        let mut duo = until_the_bell(Carrier::Wifi, CALM, 510, 285);
        script(|s| (s.skip_to, s.knock_down_at) = (NIGHT_LENGTH as u32 - 4, None));
        duo.guest.session.play_again();
        duo.host.session.play_again();
        if hitch {
            assert!(duo.pass_until(2.0, |d| matches!(d.host.phase(), Phase::Countdown(_))));
            duo.guest.stall(2.0);
        }
        assert!(duo.pass_until(8.0, |d| d.both(|p| *p == Phase::Playing)));
        assert!(duo.pass_until(12.0, |d| d.both(|p| *p == Phase::Results)));
        duo.pass(1.0);
        for phone in [&duo.host, &duo.guest] {
            let over = phone.events.iter().filter(|e| **e == Event::RunOver);
            assert_eq!(over.count(), 2, "hitch: {hitch}");
        }
    }
}

/// The act both phones show, from the score alone, turns over when the event says so.
#[test]
fn an_act_turns_over_with_its_event_on_the_guest() {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            skip_to: ACTS[1] as u32 - 3,
            ..Default::default()
        }
    });
    let mut duo = Duo::new(41, ROUGH, Carrier::Wifi, config(Scenario::Night));
    duo.play();
    let act = |w: &World| sev_sim::act_at(w.score.ticks);
    assert!(duo.pass_until(8.0, |d| d.guest.events.contains(&Event::Act { act: 1 })));
    let ticks = duo.guest.world().score.ticks as i64 - (ACTS[1] * TICK_HZ as f32) as i64;
    assert!((0..=3).contains(&ticks), "{ticks} ticks late");
    assert_eq!(act(duo.guest.world()), 1);
}

/// The guest runs into each stall, is held up by it, jumps it, and is under it as it lands. Its own samurai is where the host has it all along.
#[test]
fn prediction_holds_at_a_fallen_stall() {
    for (i, spot) in Arena::fair().stalls.iter().enumerate() {
        let across = if spot.max.x - spot.min.x < spot.max.y - spot.min.y {
            Vec2::X
        } else {
            Vec2::Y
        };
        let mid = (spot.min + spot.max) * 0.5;
        for (weather, carrier) in [(ROUGH, Carrier::Wifi), (POOR, Carrier::Bluetooth)] {
            script(|s| {
                *s = Script {
                    harmless: true,
                    place_guest: Some(mid),
                    fell_at: Some((90, 1 << i)),
                    ..Default::default()
                }
            });
            let mut duo = Duo::new(700 + i as u64, weather, carrier, config(Scenario::Quiet));
            (duo.host.thumb.idle, duo.guest.thumb.idle) = (true, true);
            duo.play();
            duo.pass(0.8);
            let start = duo.guest.session.drift().unwrap();
            // Under it as it lands, then up against it from both sides and over the top, until well after it is back up.
            let mut crossings = 0;
            let mut side = 0.0f32;
            let (mut last, mut jumped, mut held) = (duo.guest.world().players[1].pos, 0.0f32, 0);
            duo.pass(1.5);
            for step in 0..((STALL_FALL + STALL_DOWN) as u32 + 2) * 10 {
                let me = duo.guest.world().players[1].pos;
                let off = (me - mid).dot(across);
                if off.abs() > SAMURAI_RADIUS + 0.45 + 1.2 || side == 0.0 {
                    side = -off.signum();
                }
                duo.guest.thumb.hold = Some(across * side);
                if step % 17 == 0 {
                    duo.guest.thumb.tap = Some(Action::Jump);
                }
                let before = off.signum();
                duo.pass(0.1);
                let now = duo.guest.world().players[1].pos;
                crossings += ((now - mid).dot(across).signum() != before) as u32;
                held += (now.distance(me) < 0.02) as u32;
                jumped = jumped.max(now.distance(last));
                last = now;
            }
            let end = duo.guest.session.drift().unwrap();
            let mean = (end.sum - start.sum) / (end.checks - start.checks) as f32;
            println!(
                "{} over {carrier:?}: {crossings} crossings, held up {held} times, off by {:.2} mm on average, {:.2} m at worst",
                spot.id,
                mean * 1000.0,
                end.worst
            );
            assert!(
                crossings >= 3 && held >= 3,
                "{}: {crossings} crossings, held {held}",
                spot.id
            );
            assert!(mean < 0.005 && end.worst < 0.05, "{}: {end:?}", spot.id);
            // Running makes 0.62 m of it; sliding off the top of the stall adds a little.
            assert!(
                jumped < 1.2,
                "the guest's samurai went {jumped} m in a tenth of a second"
            );
            duo.guest.thumb.hold = None;
            duo.pass(2.0);
            let (a, b) = (
                duo.host.world().players[1].pos,
                duo.guest.world().players[1].pos,
            );
            assert!(a.distance(b) < 1e-3, "{a} {b}");
        }
    }
}
