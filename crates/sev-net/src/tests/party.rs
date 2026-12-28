//! Three and four phones in one room.

use super::net::*;
use super::runs::{agree_with, few_are_cut_short, is_own_bump, pieces, sorted, whole_zombies};
use crate::wire::{number, read_message, Hello, Message, ToHost};
use crate::{Closed, Phase};
use sev_sim::{Event, Mind, RunConfig, Scenario, Stance};

fn is_own_move(event: &Event, me: u8) -> bool {
    matches!(
        event,
        Event::SwingStart { player, .. } | Event::Jump { player } | Event::Roll { player } if *player == me
    )
}

/// Every phone shows the same end of the same run as the host.
fn agree(party: &Party, phones: &[usize]) {
    let host = party.phones[0].world();
    for &i in phones {
        let guest = party.phones[i].world();
        assert_eq!(pieces(host), pieces(guest), "phone {i}");
        assert_eq!(
            (host.tick, host.score, host.over),
            (guest.tick, guest.score, guest.over),
            "phone {i}"
        );
        assert_eq!(host.players.len(), guest.players.len());
        for (k, (a, b)) in host.players.iter().zip(&guest.players).enumerate() {
            assert!(
                a.pos.distance(b.pos) < 0.01,
                "phone {i}, samurai {k}: {} {}",
                a.pos,
                b.pos
            );
            assert_eq!(
                (a.balance, a.last_action_num, a.connected),
                (b.balance, b.last_action_num, b.connected),
                "phone {i}, samurai {k}"
            );
        }
    }
}

/// What the rules were given: every action of this player once, in order.
fn used_actions(player: u8) -> usize {
    let used: Vec<u32> = script(|s| {
        let theirs = s.actions.iter().filter(|a| a.1 == player);
        theirs.map(|a| a.2).collect()
    });
    assert!(
        used.first() == Some(&1) && used.windows(2).all(|w| w[1] == w[0] + 1),
        "player {player}: {used:?}"
    );
    used.len()
}

fn a_long_minute_together(phones: usize, seed: u64) {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            keeps_zombies: true,
            end_at: Some(3600),
            ..Default::default()
        }
    });
    let wanted = RunConfig {
        seed,
        ..config(Scenario::Run)
    };
    let mut party = Party::new(phones, seed, ROUGH, wanted);
    party.check = whole_zombies;
    party.play();
    assert_eq!(party.phones[0].world().players.len(), phones);
    assert!(party.pass_until(75.0, |p| p.phones[0].world().tick >= 3540));
    let in_time: Vec<u32> = party.phones.iter().map(|p| p.thumb.taps).collect();
    assert!(
        party.pass_until(5.0, |p| p.all(|p| *p == Phase::Results)),
        "{:?}",
        party.phases()
    );
    party.pass(1.0);

    let everybody: Vec<usize> = (1..phones).collect();
    agree(&party, &everybody);
    assert!(party.phones[0].world().pieces.len() > 12);
    for (i, phone) in party.phones.iter().enumerate() {
        let used = used_actions(i as u8);
        assert!(
            (in_time[i] as usize..=phone.thumb.taps as usize).contains(&used),
            "phone {i}: {used} of {}",
            phone.thumb.taps
        );
        if i == 0 {
            continue;
        }
        // Everything that happened, once each. Its own moves it has already seen, as predicted.
        let others = |e: &Event| !is_own_move(e, i as u8) && !is_own_bump(e, i as u8);
        few_are_cut_short([agree_with(&party.phones[0].events, phone, others)]);
        let drift = phone.session.drift().unwrap();
        let mean = drift.sum / drift.checks as f32;
        println!(
            "{phones} phones, phone {i}: prediction off by {:.1} mm on average, {:.2} m at worst",
            mean * 1000.0,
            drift.worst
        );
        assert!(mean < 0.05, "phone {i}: {mean}");
    }
    assert!(script(|s| s.here.is_empty()), "nobody was ever missing");
}

#[test]
fn three_phones_agree_after_a_rough_minute() {
    [5000, 5001]
        .into_iter()
        .for_each(|seed| a_long_minute_together(3, seed));
}

#[test]
fn four_phones_agree_after_a_rough_minute() {
    [6000, 6001]
        .into_iter()
        .for_each(|seed| a_long_minute_together(4, seed));
}

// --------------------------------------------------------------------------------------------------------------------------------- the room

/// What a phone sees of the seats, itself included.
pub fn seats_make_sense(party: &Party, phones: &[usize], names: &[&str]) {
    for &i in phones {
        let view = party.phones[i].session.view();
        assert_eq!(party.names(i), names, "phone {i}");
        assert!(view.seats.iter().all(|s| s.connected && !s.gone));
        assert!(view.world.players.len() > view.me as usize);
    }
}

#[test]
fn a_wifi_room_holds_four_and_no_more() {
    let mut party = Party::new(1, 1, ROUGH, config(Scenario::Run));
    let announced = |p: &Party| p.phones[0].session.host_for_tests().announced();
    assert_eq!(announced(&party), (1, 4));
    for n in 2..=4 {
        let i = party.knock();
        assert!(party.pass_until(5.0, |p| p.phones[i].phase() == Phase::Lobby));
        party.pass(0.5);
        assert_eq!(announced(&party), (n, 4));
        assert_eq!(party.phones[i].session.view().me, n - 1);
    }
    let all = ["Heron", "Otter", "Crane", "Badger"];
    seats_make_sense(&party, &[0, 1, 2, 3], &all);
    let fifth = party.knock();
    party.pass(2.0);
    assert_eq!(party.phones[fifth].phase(), Phase::Closed(Closed::RoomFull));
    party.phones.pop();
    party.play();
    assert_eq!(announced(&party), (4, 4), "nobody can join a run");
    seats_make_sense(&party, &[0, 1, 2, 3], &all);
}

#[test]
fn it_starts_when_everybody_is_ready_and_nobody_new_comes_in_after_that() {
    let mut party = Party::new(2, 2, ROUGH, config(Scenario::Run));
    party.phones[0].session.set_ready(true);
    party.pass(1.0);
    assert!(party.all(|p| *p == Phase::Lobby), "one is not ready");
    let ready = |p: &Party| -> Vec<bool> {
        let seats = &p.phones[1].session.view().seats;
        seats.iter().map(|s| s.ready).collect()
    };
    assert_eq!(ready(&party), [true, false]);
    party.phones[1].session.set_ready(true);
    party.pass(1.0);
    assert!(party.all(|p| matches!(p, Phase::Countdown(_))));
    // Too late, in the countdown as in the run, although there are seats left. They wait, and nobody notices them.
    party.knock();
    let playing = |p: &Party| {
        [0, 1]
            .iter()
            .all(|&i| p.phones[i].phase() == Phase::Playing)
    };
    assert!(party.pass_until(3.0, playing));
    party.knock();
    // Longer than they would look for a host that says nothing.
    party.pass(20.0);
    assert!(playing(&party));
    for late in [2, 3] {
        assert_eq!(party.phones[late].phases, [Phase::Connecting]);
    }
    let (seats, players) = (party.names(0).len(), party.phones[0].world().players.len());
    assert_eq!((seats, players), (2, 2));
    // The run is over: now they get in.
    party.phones[1].session.leave();
    party.phones.remove(1);
    party.pass(0.5);
    assert_eq!(party.phones[0].phase(), Phase::Interrupted);
    party.phones[0].session.play_again();
    let lobby = party.pass_until(2.0, |p| p.all(|p| *p == Phase::Lobby));
    assert!(lobby, "{:?}", party.phases());
    assert_eq!(party.phones[0].session.view().seats.len(), 3);
}

#[test]
fn second_thoughts_stop_the_countdown_for_everybody() {
    let mut party = Party::new(4, 3, ROUGH, config(Scenario::Run));
    party.all_ready();
    party.pass(1.0);
    assert!(party.all(|p| matches!(p, Phase::Countdown(_))));
    party.phones[3].session.set_ready(false);
    party.pass(0.6);
    assert!(party.all(|p| *p == Phase::Lobby));
}

/// Three ways out of a room that has not started: with a goodbye in the lobby or in the countdown, and without one.
#[test]
fn when_somebody_leaves_before_the_start_those_above_move_down() {
    for way in 0..3 {
        script(|s| *s = Script::default());
        let mut party = Party::new(4, 4, ROUGH, config(Scenario::Quiet));
        if way == 1 {
            party.all_ready();
            party.pass(1.0);
            assert!(party.all(|p| matches!(p, Phase::Countdown(_))));
        }
        if way == 2 {
            party.wire.cut(1, true);
            party.pass(5.0);
            assert!(!party.phones[3].session.view().seats[1].connected);
            assert_eq!(party.names(0).len(), 4, "its seat is held for a while");
            party.pass(9.0);
        } else {
            party.phones[1].session.leave();
            party.pass(0.6);
        }
        party.phones.remove(1);
        if way == 1 {
            // Those who are left are still ready, so it counts down again, from the beginning.
            let long = |p: &Phase| matches!(p, Phase::Countdown(left) if *left > 2.0);
            assert!(party.all(long), "{:?}", party.phases());
        } else {
            assert!(party.all(|p| *p == Phase::Lobby), "{:?}", party.phases());
        }
        seats_make_sense(&party, &[0, 1, 2], &["Heron", "Crane", "Badger"]);
        for (i, phone) in party.phones.iter().enumerate() {
            let view = phone.session.view();
            assert_eq!(view.me as usize, i);
            assert_eq!(
                view.seats[i].guest.name,
                ["Heron", "Crane", "Badger"][i],
                "it knows which one it is"
            );
        }
        if way == 1 {
            assert!(party.pass_until(5.0, |p| p.all(|p| *p == Phase::Playing)));
        } else {
            party.play();
        }
        assert_eq!(party.phones[0].world().players.len(), 3);

        // Each thumb moves its own samurai.
        script(|s| s.harmless = true);
        party.pass(1.0);
        for i in 0..3 {
            party.phones.iter_mut().for_each(|p| p.thumb.idle = true);
            party.pass(1.5);
            let before = party.phones[0].world().clone();
            party.phones[i].thumb.hold = Some(glam::Vec2::X);
            party.pass(0.5);
            party.phones[i].thumb.hold = None;
            let after = party.phones[0].world();
            for (k, (a, b)) in before.players.iter().zip(&after.players).enumerate() {
                let moved = a.pos.distance(b.pos) > 0.5;
                assert_eq!(moved, k == i, "way {way}, phone {i}, samurai {k}");
            }
        }
    }
}

// -------------------------------------------------------------------------------------------------------------------------- somebody missing

/// Four phones in a run in which nobody goes down.
pub fn four_playing(seed: u64, weather: Weather) -> Party {
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            keeps_zombies: true,
            ..Default::default()
        }
    });
    let mut party = Party::new(4, seed, weather, config(Scenario::Run));
    party.check = whole_zombies;
    party.play();
    party.pass(3.0);
    party
}

fn is_away(party: &Party, phone: usize, samurai: usize) -> bool {
    let samurai = &party.phones[phone].world().players[samurai];
    let away = matches!(samurai.stance, Stance::Away { .. });
    assert!(!away || !samurai.connected);
    away
}

/// Which of these phones have only ever been playing since the run began.
pub fn never_stopped(party: &Party, phones: &[usize]) {
    for &i in phones {
        assert_eq!(party.phones[i].phases, [Phase::Playing], "phone {i}");
    }
}

pub fn forget_phases(party: &mut Party) {
    party.phones.iter_mut().for_each(|p| p.phases.clear());
}

fn who_was_missing() -> Vec<(u8, bool)> {
    script(|s| s.here.iter().map(|h| (h.1, h.2)).collect())
}

/// Two guests drop in the same second. One comes back after five, the other never does, and the last two do not notice more than that.
#[test]
fn of_two_that_drop_out_together_one_comes_back_and_one_does_not() {
    for (seed, weather) in [(10, CALM), (11, ROUGH), (12, ROUGH)] {
        let mut party = four_playing(seed, weather);
        forget_phases(&mut party);
        let (start, began) = (party.phones[0].world().tick, party.wire.net().now);
        party.wire.cut(1, true);
        party.pass(0.4);
        party.wire.cut(2, true);
        party.pass(2.6);
        for phone in [0, 3] {
            assert!(is_away(&party, phone, 1) && is_away(&party, phone, 2));
            assert!(!is_away(&party, phone, 0) && !is_away(&party, phone, 3));
            let seats = &party.phones[phone].session.view().seats;
            let state: Vec<(bool, bool)> = seats.iter().map(|s| (s.connected, s.gone)).collect();
            let missing = (false, false);
            assert_eq!(state, [(true, false), missing, missing, (true, false)]);
        }
        assert!(matches!(
            party.phones[1].phase(),
            Phase::Waiting { seat: 0, .. }
        ));
        party.pass(2.0);

        party.wire.cut(1, false);
        party.phones[1].events.clear();
        assert!(
            party.pass_until(3.0, |p| !is_away(p, 0, 1)
                && !is_away(p, 1, 1)
                && !is_away(p, 3, 1)),
            "back in the run"
        );
        assert_eq!(party.phones[1].phase(), Phase::Playing);
        assert_eq!(party.phones[1].session.view().me, 1, "in its own seat");
        assert!(
            party.phones[0].world().players[1].shield > 0.0,
            "a moment to look around"
        );
        // Its thumb works again.
        let before = script(|s| s.actions.len());
        party.pass(4.0);
        let actions = script(|s| s.actions[before..].iter().filter(|a| a.1 == 1).count());
        assert!(actions > 0, "seed {seed}: its presses count again");

        // The other one's ten seconds are over by now.
        party.pass(3.0);
        for phone in [0, 1, 3] {
            let seats = &party.phones[phone].session.view().seats;
            assert!(seats[2].gone && !seats[2].connected, "phone {phone}");
            assert!(!seats[1].gone && seats[1].connected);
            let left = |e: &&Event| matches!(e, Event::PlayerLeft { player: 2 });
            assert_eq!(party.phones[phone].events.iter().filter(left).count(), 1);
        }
        assert_eq!(party.phones[2].phase(), Phase::Interrupted);
        assert!(!party.phones[0].session.view().partner_left);
        assert_eq!(who_was_missing(), [(1, false), (2, false), (1, true)]);

        // Sixty ticks a second all the while, whoever was missing.
        never_stopped(&party, &[0, 3]);
        let ticks = (party.phones[0].world().tick - start) as f64;
        let seconds = party.wire.net().now - began;
        assert!(
            (ticks - seconds * 60.0).abs() < 5.0,
            "{ticks} in {seconds} s"
        );

        let end = party.phones[0].world().tick + 300;
        script(|s| s.end_at = Some(end));
        party.pass(7.0);
        for phone in [0, 1, 3] {
            assert_eq!(party.phones[phone].phase(), Phase::Results);
        }
        agree(&party, &[1, 3]);

        // One more: those who are still here ask for it, the one that is gone is not waited for, and its seat goes.
        for phone in [0, 1, 3] {
            party.phones[phone].session.play_again();
        }
        party.phones.remove(2);
        assert!(party.pass_until(4.0, |p| p.all(|p| *p == Phase::Playing)));
        seats_make_sense(&party, &[0, 1, 2], &["Heron", "Otter", "Badger"]);
        assert_eq!(party.phones[2].session.view().me, 2);
        assert_eq!(party.phones[0].world().players.len(), 3);
    }
}

/// Two phones that come back at the same moment, in the other order, each get their own seat.
#[test]
fn everybody_comes_back_to_their_own_seat() {
    let mut party = four_playing(20, ROUGH);
    for phone in [3, 1] {
        party.wire.cut(phone, true);
    }
    party.pass(4.0);
    for phone in [3, 1] {
        party.wire.cut(phone, false);
        party.pass(0.05);
    }
    assert!(party.pass_until(4.0, |p| p.all(|p| *p == Phase::Playing)
        && (0..4).all(|i| (0..4).all(|k| !is_away(p, i, k)))));
    seats_make_sense(
        &party,
        &[0, 1, 2, 3],
        &["Heron", "Otter", "Crane", "Badger"],
    );
    for (i, phone) in party.phones.iter().enumerate() {
        assert_eq!(phone.session.view().me as usize, i);
    }
}

/// Back after eleven seconds: the run goes on without it, but it can play the next one.
#[test]
fn a_phone_that_comes_back_too_late_sits_out_until_the_next_run() {
    let mut party = four_playing(21, ROUGH);
    forget_phases(&mut party);
    party.wire.cut(2, true);
    party.pass(13.0);
    assert_eq!(party.phones[2].phase(), Phase::Interrupted);
    party.wire.cut(2, false);
    party.pass(3.0);
    assert_eq!(party.phones[2].phase(), Phase::Interrupted);
    never_stopped(&party, &[0, 1, 3]);
    assert!(party.phones[0].session.view().seats[2].gone);

    let end = party.phones[0].world().tick + 60;
    script(|s| s.end_at = Some(end));
    party.pass(3.0);
    assert_eq!(party.phones[0].phase(), Phase::Results);
    script(|s| s.end_at = None);
    party.phones[2].session.play_again();
    party.pass(1.5);
    for phone in [0, 1, 3] {
        let seats = &party.phones[phone].session.view().seats;
        assert!(seats[2].connected && !seats[2].gone && seats[2].ready);
        party.phones[phone].session.play_again();
    }
    assert!(
        party.pass_until(4.0, |p| p.all(|p| *p == Phase::Playing)),
        "{:?}",
        party.phases()
    );
    seats_make_sense(
        &party,
        &[0, 1, 2, 3],
        &["Heron", "Otter", "Crane", "Badger"],
    );
}

/// A goodbye in a run of four: no waiting, and no way back.
#[test]
fn a_run_of_four_goes_on_when_one_leaves_and_when_all_do() {
    let mut party = four_playing(22, ROUGH);
    forget_phases(&mut party);
    party.phones[1].session.leave();
    party.pass(1.0);
    for phone in [0, 2, 3] {
        let seats = &party.phones[phone].session.view().seats;
        assert!(seats[1].gone && !seats[1].connected && is_away(&party, phone, 1));
    }
    never_stopped(&party, &[0, 2, 3]);
    party.phones[2].session.leave();
    party.phones[3].session.leave();
    party.pass(1.0);
    assert!(party.phones[0].session.view().partner_left);
    never_stopped(&party, &[0]);
    let end = party.phones[0].world().tick + 60;
    script(|s| s.end_at = Some(end));
    party.pass(2.0);
    assert_eq!(party.phones[0].phase(), Phase::Results);
    party.phones[0].session.play_again();
    party.pass(0.1);
    assert_eq!(party.phones[0].phase(), Phase::Lobby);
    assert_eq!(party.names(0), ["Heron"]);
}

#[test]
fn a_run_that_began_with_two_still_waits_although_the_room_holds_four() {
    script(|s| s.no_knockdowns = true);
    let mut party = Party::new(2, 23, ROUGH, config(Scenario::Run));
    party.play();
    party.pass(2.0);
    party.wire.cut(1, true);
    party.pass(4.0);
    let waiting = |p: &Phase| matches!(p, Phase::Waiting { .. });
    assert!(party.all(waiting), "{:?}", party.phases());
    let stopped = script(|s| s.ticks);
    party.pass(2.0);
    assert_eq!(script(|s| s.ticks), stopped);
    party.wire.cut(1, false);
    assert!(party.pass_until(8.0, |p| p.all(|p| *p == Phase::Playing)));
    assert!(
        script(|s| s.here.is_empty()),
        "the rules hear nothing of it"
    );
}

#[test]
fn anybody_can_pause_and_anybody_can_resume() {
    let mut party = four_playing(24, ROUGH);
    for (by, other) in [(3u8, 1), (1, 2), (0, 3)] {
        party.phones[by as usize].session.pause();
        party.pass(1.0);
        assert_eq!(party.phases(), vec![Phase::Paused { by }; 4]);
        let stopped = script(|s| s.ticks);
        party.pass(3.0);
        assert_eq!(script(|s| s.ticks), stopped, "time stands still");
        agree(&party, &[1, 2, 3]);
        party.phones[other].session.resume();
        party.pass(1.0);
        assert!(party.all(|p| matches!(p, Phase::Resuming(_))));
        assert!(party.pass_until(3.0, |p| p.all(|p| *p == Phase::Playing)));
        party.pass(1.0);
    }
}

/// The one who paused drops out: the others are not stuck. And nobody runs out of time while the clock stands still.
#[test]
fn a_pause_outlives_the_phone_that_asked_for_it() {
    let mut party = four_playing(25, CALM);
    party.phones[3].session.pause();
    party.pass(0.5);
    party.wire.cut(3, true);
    party.pass(6.0);
    assert_eq!(party.phones[1].phase(), Phase::Paused { by: 3 });
    party.phones[1].session.resume();
    party.pass(4.0);
    for phone in [0, 1, 2] {
        assert_eq!(party.phones[phone].phase(), Phase::Playing);
        assert!(is_away(&party, phone, 3));
        assert!(!party.phones[phone].session.view().seats[3].gone);
    }
}

#[test]
fn when_the_host_leaves_everybody_keeps_the_same_result() {
    for seed in [30, 31, 32] {
        let mut party = four_playing(seed, ROUGH);
        // One of them on a much worse link than the rest, so that they have not all seen the same.
        let slow = Weather {
            latency: 0.25,
            ..ROUGH
        };
        party.wire.net().special.push((2, slow));
        party.pass(3.0);
        let newest: Vec<u32> = party.phones.iter().map(|p| p.world().score.ticks).collect();
        party.phones[0].session.leave();
        party.pass(1.0);
        let scores: Vec<_> = party.phones.iter().map(|p| p.world().score).collect();
        assert!(scores.windows(2).all(|w| w[0] == w[1]), "{scores:?}");
        assert!(scores[0].ticks + 60 > newest[0] && scores[0].ticks > 300);
        assert_eq!(party.phones[0].phase(), Phase::Closed(Closed::Left));
        for phone in &party.phones[1..] {
            assert_eq!(phone.phase(), Phase::Closed(Closed::HostLeft));
        }
    }
    // Its battery dies: they wait for it, and then keep what they last saw.
    let mut party = four_playing(33, CALM);
    party.wire.set_up(false);
    party.pass(5.0);
    for phone in &party.phones[1..] {
        assert!(matches!(phone.phase(), Phase::Waiting { seat: 0, .. }));
    }
    party.pass(8.0);
    for phone in &party.phones[1..] {
        assert_eq!(phone.phase(), Phase::Interrupted);
    }
    let ticks = party.phones[1..].iter().map(|p| p.world().score.ticks);
    let (least, most) = (ticks.clone().min().unwrap(), ticks.max().unwrap());
    assert!(most - least <= 2 && least > 150, "{least} {most}");
}

// ------------------------------------------------------------------------------------------------------------------------------- strangers

/// Everything a hello can say about this seat, from somebody who has heard all but its token.
fn claims(room: u64, join: u64) -> Vec<Hello> {
    let mut all = Vec::new();
    for back in [Some(room), Some(room ^ 1), None] {
        for gave_up in [false, true] {
            all.push(Hello {
                guest: guest("Crane", 2),
                back,
                join,
                attempt: 1000,
                gave_up,
                echo: None,
                proof: None,
            });
        }
    }
    all
}

/// Tries each of these from this phone's address, with a token that is wrong. Nobody gets anything but a refusal.
fn all_refused(party: &mut Party, phone: usize, hellos: Vec<Hello>) {
    for hello in hellos {
        let mut crow = Crow::with(&party.wire, phone, hello);
        crow.token = Some([7; 16]);
        crow.knock();
        crow.lives(party, 0.3);
        assert!(!crow.seated && crow.refused == Some(Some(Closed::RoomFull)));
    }
}

fn room_and_joins(party: &Party) -> (u64, Vec<u64>) {
    let host = party.phones[0].session.host_for_tests();
    (host.room(), host.join_ids())
}

/// With a phone missing, its seat is worth stealing. Nobody gets it, or gets it freed, without its token.
#[test]
fn a_stranger_cannot_take_or_free_a_seat() {
    let mut party = four_playing(40, CALM);
    party.wire.cut(2, true);
    party.pass(3.0);
    forget_phases(&mut party);
    let (room, joins) = room_and_joins(&party);
    let before = who_was_missing();
    assert_eq!(before, [(2, false)]);
    let hellos = joins.into_iter().flat_map(|join| claims(room, join));
    all_refused(&mut party, 9, hellos.collect());
    assert_eq!(who_was_missing(), before, "nobody has come or gone");
    never_stopped(&party, &[0, 1, 3]);
    assert!(is_away(&party, 0, 2) && !party.phones[0].session.view().seats[2].gone);
    // The real one still gets back in.
    party.wire.cut(2, false);
    assert!(
        party.pass_until(3.0, |p| p.phones[2].phase() == Phase::Playing
            && !is_away(p, 0, 2))
    );
    seats_make_sense(
        &party,
        &[0, 1, 2, 3],
        &["Heron", "Otter", "Crane", "Badger"],
    );
}

/// The same in the lobby, while the phone is there and while it is not, and by name and crest alone: a name proves nothing.
#[test]
fn a_stranger_cannot_take_or_free_a_seat_in_the_lobby_either() {
    let mut party = Party::new(4, 43, CALM, config(Scenario::Run));
    let all = ["Heron", "Otter", "Crane", "Badger"];
    party.phones[2].session.set_ready(true);
    for missing in [false, true] {
        party.wire.cut(2, missing);
        party.pass(if missing { 2.0 } else { 0.2 });
        let (room, joins) = room_and_joins(&party);
        let mut hellos: Vec<Hello> = joins.iter().flat_map(|j| claims(room, *j)).collect();
        hellos.extend(claims(room, 12345));
        all_refused(&mut party, 9, hellos);
        assert_eq!(room_and_joins(&party).1, joins);
        let seat = &party.phones[0].session.view().seats[2];
        assert_eq!((seat.connected, seat.ready), (!missing, !missing));
    }
    party.wire.cut(2, false);
    assert!(party.pass_until(3.0, |p| p.phones[2].phase() == Phase::Lobby));
    party.pass(0.5);
    seats_make_sense(&party, &[0, 1, 2, 3], &all);
}

/// Forged hellos on a guest's own link, with everything right but the proof, dozens a second: in the lobby and in a run that guest is as it was, and
/// what it asks for is heard as promptly as ever.
#[test]
fn forged_hellos_on_a_guests_own_link_change_nothing_about_it() {
    let mut party = Party::new(4, 44, CALM, config(Scenario::Run));
    script(|s| {
        *s = Script {
            no_knockdowns: true,
            ..Default::default()
        }
    });
    let (room, joins) = room_and_joins(&party);
    // One phone has been removed, so there is an answer that ends a session.
    party.phones[0].session.remove(3);
    party.pass(0.3);
    party.phones.pop();
    let secret = *party.phones[0].session.secret_for_tests();
    let mut attempt = 1_000_000;
    // By somebody who hears all that is said: the session, the numbers and the join ids, but not what a token makes of them.
    let mut forge = |party: &mut Party, seconds: f64| {
        for _ in 0..(seconds * 50.0) as u32 {
            let session = party.phones[1].session.session_id_for_tests();
            for join in [joins[0], joins[1], joins[2], 1] {
                for mut hello in claims(room, join) {
                    attempt += 1;
                    (hello.attempt, hello.proof) = (attempt, Some([9; 16]));
                    hello.echo = Some(number(&secret, "phone 1", join));
                    party.wire.pour(1, [first_packet(session, hello)]);
                }
            }
            party.pass(0.02);
        }
    };
    party.phones[1].session.set_ready(true);
    forge(&mut party, 3.0);
    let seat = |p: &Party| p.phones[0].session.view().seats[1].clone();
    assert!(seat(&party).ready && seat(&party).connected);
    assert_eq!(party.phones[1].phases, [Phase::Connecting, Phase::Lobby]);
    party.phones[1].session.set_ready(false);
    forge(&mut party, 0.2);
    assert!(!seat(&party).ready, "it is still heard at once");

    party.play();
    forget_phases(&mut party);
    forge(&mut party, 5.0);
    assert!(who_was_missing().is_empty());
    never_stopped(&party, &[0, 1, 2]);
    party.phones[1].session.pause();
    forge(&mut party, 0.2);
    assert_eq!(party.phones[0].phase(), Phase::Paused { by: 1 });
}

/// A guest's own token opens its own seat only.
#[test]
fn a_guest_cannot_come_back_as_another_guest() {
    let mut party = four_playing(41, CALM);
    party.wire.cut(2, true);
    party.pass(3.0);
    let (room, joins) = room_and_joins(&party);
    let own = party.phones[0].session.host_for_tests().token_for_tests(1);
    let mut crow = Crow::with(&party.wire, 9, claims(room, joins[1]).remove(1));
    crow.token = Some(own);
    crow.knock();
    crow.lives(&mut party, 0.3);
    assert!(crow.hello.echo.is_some() && !crow.seated);
    assert_eq!(crow.refused, Some(Some(Closed::RoomFull)));
    assert_eq!(who_was_missing(), [(2, false)]);
    assert!(!party.phones[0].session.view().seats[2].gone);
}

/// The hello with which a phone came back, sent again by somebody who heard it: from the same address, and from another.
#[test]
fn a_copy_of_a_returning_phones_hello_does_nothing() {
    let mut party = four_playing(45, CALM);
    party.wire.net().tape = Some(Vec::new());
    party.wire.cut(1, true);
    party.pass(3.0);
    party.wire.cut(1, false);
    party.pass(3.0);
    let tape = party.wire.net().tape.take().unwrap();
    let copies: Vec<Vec<u8>> = tape.into_iter().filter(|p| is_a_proof(p)).collect();
    assert!(!copies.is_empty());
    assert_eq!(who_was_missing(), [(1, false), (1, true)]);
    forget_phases(&mut party);
    party.wire.pour(1, copies.clone());
    let mut link = party.wire.dial_as(9).unwrap();
    copies.iter().for_each(|p| link.send(p));
    party.pass(3.0);
    assert_eq!(std::iter::from_fn(|| link.recv()).count(), 0);
    assert_eq!(who_was_missing(), [(1, false), (1, true)]);
    never_stopped(&party, &[0, 1, 2, 3]);
}

fn is_a_proof(packet: &[u8]) -> bool {
    super::links::messages(packet).iter().any(|m| {
        matches!(
            read_message::<ToHost>(m),
            Some(Message::Control(ToHost::Hello(Hello {
                proof: Some(_),
                ..
            })))
        )
    })
}

/// Ticks after which a hurt no longer goes with the runner, counted here from where it was drawn nearest.
const LATEST_FROM_NEAREST: f64 = 18.0;

/// The same as for two phones, for each of three guests: the runner is after one of them, and only that one is hurt, if touched.
#[test]
fn a_runner_going_by_hurts_only_whom_it_touches_in_every_seat() {
    for (n, weather) in [CALM, ROUGH].into_iter().enumerate() {
        for seat in 1..4usize {
            for side in [-0.86, 0.0, 0.86] {
                script(|s| {
                    *s = Script {
                        harmless: true,
                        // Far enough from where the others stand for the run to end before it gets there.
                        place_guest: Some(glam::Vec2::new(0.0, -4.0)),
                        runner: Some((150, side, seat)),
                        ..Default::default()
                    }
                });
                let seed = 60 + 10 * n as u64 + seat as u64;
                let mut party = Party::new(4, seed, weather, config(Scenario::Quiet));
                party.phones.iter_mut().for_each(|p| p.thumb.idle = true);
                party.play();
                let (mut nearest, mut since, mut blow) = (f32::MAX, 0.0, None);
                for _ in 0..4500 {
                    party.pass(0.001);
                    since += 0.06;
                    let phone = &party.phones[seat];
                    let world = phone.world();
                    if !matches!(world.pieces[0].mind, Mind::Strike { .. }) {
                        continue;
                    }
                    let gap = world.pieces[0].pos.distance(world.players[seat].pos);
                    if gap < nearest {
                        (nearest, since) = (gap, 0.0);
                    }
                    let hurt = |e: &Event| matches!(e, Event::Hurt { player, .. } if *player as usize == seat);
                    if blow.is_none() && phone.events.iter().any(hurt) {
                        blow = Some((nearest, since));
                    }
                }
                let hurts = |e: &&Event| matches!(e, Event::Hurt { .. });
                let count = party.phones[0].events.iter().filter(hurts).count();
                if side == 0.0 {
                    let (gap, late) =
                        blow.unwrap_or_else(|| panic!("seat {seat}: it went through"));
                    println!("seat {seat}: hurt {late:.1} ticks after it was drawn nearest");
                    assert!(gap < 0.8, "seat {seat}: hurt from {gap} m away");
                    assert!(
                        late <= LATEST_FROM_NEAREST,
                        "seat {seat}: hurt {late} ticks later"
                    );
                    assert_eq!(count, 1, "nobody else is hurt");
                } else {
                    assert!((0.8..0.95).contains(&nearest), "seat {seat}: {nearest} m");
                    assert_eq!(
                        (blow, count),
                        (None, 0),
                        "seat {seat}: hurt without a touch"
                    );
                }
            }
        }
    }
}

/// Phones out of range at any moment, one after another or all at once, some of them while they are still coming back, with pauses in between
/// and sometimes one that leaves for good. The host always gets to the end, everybody else has the same end or was told that they are out,
/// and whoever is left can play again.
#[test]
fn chaos_among_four_never_leaves_anybody_stuck() {
    let (mut same, mut out, mut left) = (0, 0, 0);
    for seed in seeds(8000) {
        script(|s| {
            *s = Script {
                no_knockdowns: true,
                end_at: Some(2400),
                ..Default::default()
            }
        });
        let mut party = Party::new(4, seed, ROUGH, config(Scenario::Run));
        party.play();
        let mut dice = Dice(seed);
        for _ in 0..12 {
            party.pass(0.1 + dice.unit() * 2.5);
            let phone = 1 + dice.below(party.phones.len() - 1);
            match dice.below(8) {
                0 => party.wire.sever(),
                1 => party.wire.set_up(false),
                2 => party.phones[phone].session.pause(),
                3 if party.phones.len() == 4 && dice.below(3) == 0 => {
                    party.phones[3].session.leave();
                    party.pass(0.5);
                    party.phones.pop();
                    left += 1;
                }
                _ => {
                    let cut = party.wire.net().cut.contains(&phone);
                    party.wire.cut(phone, !cut);
                }
            }
            party.pass(dice.unit() * 3.0 + if dice.below(8) == 0 { 9.0 } else { 0.0 });
            party.wire.set_up(true);
            if dice.below(2) == 0 {
                party.phones[0].session.resume();
            }
        }
        (1..4).for_each(|phone| party.wire.cut(phone, false));
        for _ in 0..70 {
            if party.phones[0].phase() == Phase::Results {
                break;
            }
            party.phones[0].session.resume();
            party.pass(1.0);
        }
        party.pass(13.0);
        assert_eq!(party.phones[0].phase(), Phase::Results, "seed {seed}");
        for player in 0..4u8 {
            let used: Vec<u32> = script(|s| {
                let theirs = s.actions.iter().filter(|a| a.1 == player);
                theirs.map(|a| a.2).collect()
            });
            assert!(
                used.windows(2).all(|w| w[1] > w[0]),
                "seed {seed}: {used:?}"
            );
        }
        for (i, phone) in party.phones.iter().enumerate().skip(1) {
            let (end, score) = (party.phones[0].world().score, phone.world().score);
            match phone.phase() {
                Phase::Results => assert_eq!(score, end, "seed {seed}, phone {i}"),
                Phase::Interrupted => assert!(score.ticks <= end.ticks),
                other => panic!("seed {seed}, phone {i}: {other:?}"),
            }
            same += (phone.phase() == Phase::Results) as u32;
            out += (phone.phase() == Phase::Interrupted) as u32;
        }
        // Those that were out ask first: the room has to have them back before the rest are ready.
        for phone in party.phones.iter_mut().rev() {
            phone.session.play_again();
        }
        let again = |p: &Party| p.all(|p| *p == Phase::Playing);
        let phones = party.phones.len();
        if !party.pass_until(9.0, again) {
            // Whoever was not connected at that moment may have missed the start, and waits for the next. Or the host found itself alone and went back
            // to the lobby, where the others are new: then it takes a press from everybody, and that must do.
            let late = |p: &Phone| p.phase() == Phase::Connecting;
            party.phones.retain(|p| !late(p));
            if party.phones[0].phase() == Phase::Lobby {
                party.all_ready();
            }
            assert!(
                party.pass_until(6.0, again),
                "seed {seed}: {:?}",
                party.phases()
            );
        }
        let names: Vec<String> = party.names(0);
        assert!(
            names.len() >= 2 && names.len() <= phones,
            "seed {seed}: {names:?}"
        );
        for phone in &party.phones {
            let view = phone.session.view();
            assert_eq!(view.seats[view.me as usize].guest.crest, phone.crest);
        }
    }
    println!("chaos of four: {same} saw the end, {out} were out, {left} left");
}

/// Who this phone has last been told is down.
fn told_down(events: &[Event]) -> [bool; 4] {
    let mut down = [false; 4];
    for event in events {
        match *event {
            Event::Down { player } => down[player as usize] = true,
            Event::Rescued { fallen, .. } => down[fallen as usize] = false,
            _ => {}
        }
    }
    down
}

/// Events from a gap are gone: hundreds of cuts at once would help nobody. But whatever a player would miss is told on the way back, if it is
/// still so, and once: who is down, who is up again, who has left, the act and the end.
#[test]
fn what_a_player_would_miss_is_told_after_a_dropout() {
    let (mut told, mut changed) = (0, 0);
    for seed in seeds(9000).start..seeds(9000).end.max(9024) {
        script(|s| {
            *s = Script {
                skip_to: [60, 95, 190, 280][seed as usize % 4],
                ..Default::default()
            }
        });
        let phones = 2 + seed as usize % 3;
        let mut party = Party::new(phones, seed, ROUGH, config(Scenario::Night));
        party.play();
        let mut dice = Dice(seed);
        let gone_for_good = phones == 4 && seed % 2 == 0;
        for round in 0..4 {
            party.pass(1.0 + dice.unit() * 6.0);
            let before = told_down(&party.phones[1].events);
            match dice.below(3) {
                0 => party.wire.sever(),
                1 => party.wire.cut(1, true),
                _ => party.wire.set_up(false),
            }
            if gone_for_good && round == 1 {
                // The others hear of this only when they are back themselves.
                party.phones[3].session.leave();
                party.wire.cut(3, true);
            }
            party.pass(1.6 + dice.unit() * 5.0);
            party.wire.set_up(true);
            party.wire.cut(1, false);
            party.pass(4.0);
            changed += (before != told_down(&party.phones[1].events)) as u32;
        }
        let over = |p: &Party| p.phones[0].world().over.is_some();
        party.pass_until(40.0, over);
        // Nothing is on its way any more.
        party.phones[0].session.pause();
        party.pass(4.0);
        let lasting = |e: &Event| {
            matches!(
                e,
                Event::Act { .. } | Event::PlayerLeft { .. } | Event::RunOver
            )
        };
        let host = party.phones[0].events.clone();
        let here = if gone_for_good { 3 } else { phones };
        for phone in &party.phones[1..here] {
            if phone.phase() == Phase::Interrupted {
                continue;
            }
            let who = format!("seed {seed}, phone {}", phone.crest);
            assert_eq!(
                sorted(&phone.events, lasting),
                sorted(&host, lasting),
                "{who}"
            );
            for (k, down) in told_down(&phone.events).into_iter().enumerate() {
                let samurai = phone.world().players.get(k);
                let left = host.contains(&Event::PlayerLeft { player: k as u8 });
                assert!(
                    left || samurai.is_none_or(|s| (s.balance == 0) == down),
                    "{who}: samurai {k} is not as the player was told"
                );
            }
            told += 1;
        }
    }
    println!("{told} lists compared, {changed} with somebody down or up again around a gap");
    assert!(told > 25 && changed > 3, "{told} {changed}");
}
