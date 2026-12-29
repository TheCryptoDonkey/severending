use crate::{
    inputs::{InputQueue, Played},
    window::*,
    wire::{Inputs, NumberedAction},
    *,
};

fn key(seat: u8, kind: Short) -> Key {
    Key {
        generation: 11,
        seat,
        piece: 417,
        wind: 0,
        target: 1,
        kind,
        token: 100 + seat as u64,
    }
}
fn moment(tick: u32) -> Local {
    Local {
        tick,
        us: tick as u64 * 1_000_000 / 60,
    }
}
fn timestamp(tenths: i32) -> u64 {
    tenths as u64 * 1_000_000 / 600
}
fn slot(seq: u32, a: Option<Action>) -> Slot {
    Slot {
        epoch: 9,
        seq,
        before: 0,
        action: a,
        mv: [0, 0],
    }
}
fn clear(s: &Samurai, k: Key) -> bool {
    sim::clears(s, k.kind.attack(), Band::Low, Place::Fair)
}
fn delivered(epoch: u8, seq: u32, actions: Vec<NumberedAction>) -> Inputs {
    let p = Inputs {
        epoch,
        newest: seq,
        mvs: vec![[0, 0]; 10],
        actions,
        have: None,
    };
    Inputs::read(&p.write()).expect("real wire codec")
}
fn demand(seat: u8, kind: Short) -> Window {
    Window::new(key(seat, kind), 9, moment(0), Policy::Assisted).unwrap()
}
#[derive(Clone, Copy)]
struct Plan {
    draw: i32,                // first presented cue, in tenths of a tick
    up_us: i32,               // host-quantized uplink in microseconds
    loss: Option<(i32, i32)>, // [first poll suppressed, first poll restored)
    stall: Option<(i32, i32)>,
    cap: u32,
    seat: u8,
    kind: Short,
    ack: bool,
    cancel: bool,
    shaded: bool,
    poll_interval: i32, // host ticks between genuine guest polls
}
impl Plan {
    fn uplink_gap() -> Self {
        Self {
            draw: 132,
            up_us: 112_000,
            loss: Some((33, 57)),
            stall: None,
            cap: 17,
            seat: 1,
            kind: Short::HandGrab,
            ack: true,
            cancel: false,
            shaded: false,
            poll_interval: 1,
        }
    }
    fn healthy() -> Self {
        Self {
            draw: 68,
            loss: None,
            ..Self::uplink_gap()
        }
    }
}
#[derive(Debug)]
struct Trace {
    first_report: Option<u32>,
    poll: Option<i32>,
    used: Option<u32>,
    baseline_used: Option<u32>,
    baseline_jump: bool,
    applied: u32,
    outcome: Outcome,
    cost: u32,
    deadline: u32,
    active: u32,
    actionable: bool,
    no_earlier_action: bool,
    issued_key: Key,
    struck_key: Option<Key>,
    elapsed_since_report_sufficient: bool,
}

/// The same synthetic traffic drives the released queue and an extended copy
/// that can recover one real command. Only the guest's response changes
/// between the no-action and jump trials.
fn drive(p: Plan, press: bool) -> Trace {
    // The test oracle fixes 330 ms independently of the proposed rule.
    const REACTION_TENTHS: i32 = 198;
    let k = key(p.seat, p.kind);
    let d = sim::wind_ticks(k.kind.attack(), p.cap);
    let mut capture = Capture::new(k);
    let mut w = demand(p.seat, p.kind);
    let mut budget = Budget::default();
    let (mut q, mut old) = (InputQueue::new(), InputQueue::new());
    q.start(9);
    old.start(9);
    let mut log = Played::new(0);
    let idx = p.seat as usize;
    let n = idx + 1;
    let mut arena = sim::ArenaCase::new(n, k, p.cap, vec![k]);
    if p.shaded {
        arena.world.players[idx].shield = 2.;
    }
    let mut reference = sim::Reference::from(&arena);
    let mut hurts = 0;
    let mut report = None;
    let mut shown = false;
    let mut response = None;
    let mut offer = None;
    let mut first_sequence = None;
    let mut used = None;
    let mut baseline_used = None;
    let mut applied = 0;
    let mut baseline_jump = false;
    let mut active = 0;
    let mut terminal = 0;
    let mut struck_key = None;
    let mut actionable = false;
    let mut no_earlier_action = true;
    let mut guest_seq = 100;
    let mut last_sent = -25i32;
    let mut latest = None;
    let mut packets: Vec<(u32, Inputs, bool, Option<Seal>)> = vec![];
    // Start well before the warning. Each non-frozen poll can carry the
    // original seal again after loss. A freeze generates no synthetic polls.
    for f in -24i32..=90 {
        if f % p.poll_interval != 0 {
            continue;
        }
        let real = f * 10 + 1;
        if p.stall.is_some_and(|(a, b)| (a..b).contains(&f)) {
            continue;
        }
        let start = guest_seq + 1;
        guest_seq += (f - last_sent).clamp(1, 5) as u32;
        last_sent = f;
        if real >= p.draw && !shown {
            capture.draw_complete(k, timestamp(p.draw));
            shown = true;
        }
        let trial = if shown && real >= p.draw + REACTION_TENTHS && response.is_none() {
            response = Some(real);
            first_sequence = Some(start);
            press.then_some(Action::Jump)
        } else {
            None
        };
        if shown {
            offer = capture.poll(timestamp(real), slot(start, trial), true);
        }
        if let Some(a) = trial {
            latest = Some(NumberedAction {
                num: 1,
                seq: start,
                action: a,
            });
        }
        if p.loss.is_some_and(|(a, b)| (a..b).contains(&f)) {
            continue;
        }
        let at = (real * 100_000 + p.up_us * 60 + 999_999).div_euclid(1_000_000);
        if at < 0 {
            continue;
        }
        let packet = delivered(9, guest_seq, latest.into_iter().collect());
        packets.push((at as u32, packet, shown, offer));
    }
    for t in 0..=d + GRACE_TICKS + 3 {
        let now = moment(t);
        for (_, packet, visible, seal) in packets.iter().filter(|(at, ..)| *at == t) {
            old.push(packet);
            let replies = seal.iter().map(|s| (s.key.token, s.slot)).collect::<Vec<_>>();
            let bytes = wire::write_bound(packet, &replies).unwrap();
            let (frame, replies) = wire::read_bound(&bytes).unwrap();
            q.push(&frame);
            if *visible && p.ack {
                report.get_or_insert(t);
                w.presented(k, true);
            }
            for (token, slot) in replies {
                assert_eq!(token, k.token);
                let _ = w.receive(now, Seal { key: k, slot });
            }
        }
        let previous = arena.world.players[idx].clone();
        let raw = old.take();
        let (input, confirmed) = q.take_bound(&mut log, w.ticket());
        let (free, jumped) = sim::advance_traced(&mut arena.world.players[idx], input, p.seat);
        if jumped {
            applied += 1;
        }
        if raw.action == Some(Action::Jump) {
            baseline_used = Some(t);
        }
        sim::advance(&mut reference.world.players[idx], raw, p.seat);
        if let Some(s) = confirmed {
            if p.draw == 132 && p.loss == Some((33, 57)) && p.stall.is_none() {
                assert!(!log.real_for_pace());
            }
            assert_eq!(Some(s.seq), first_sequence, "no substitute sequence");
            assert_eq!(s.input(), input);
            assert_eq!(used, None, "same action cannot execute twice");
            actionable = matches!(previous.stance, Stance::Free) && previous.shield == 0.;
            used = Some(t);
            w.used(now, s, &previous, free, jumped);
        } else if used.is_none() && input.action.is_some() {
            no_earlier_action = false;
        }
        arena.world.tick = t;
        reference.world.tick = t;
        arena.events.clear();
        reference.events.clear();
        for j in 0..idx {
            // The host jumps on the last legal tick. Other healthy guests
            // alternate between standing and jumping with a longer lead.
            let c = if j % 2 == 0 && t == d - 3 - j as u32 {
                slot(1, Some(Action::Jump)).input()
            } else {
                PlayerInput::default()
            };
            let did = sim::advance(&mut arena.world.players[j], c, j as u8);
            assert_eq!(did, c.action.is_some());
            sim::advance(&mut reference.world.players[j], c, j as u8);
        }
        if p.cancel && t == d - 1 {
            arena.world.pieces[0].mind = Mind::Roam;
        }
        if t > 0 {
            arena.tick_piece(0);
        }
        if let Mind::Strike { attack, .. } = arena.world.pieces[0].mind {
            assert_eq!(attack, k.kind.attack());
            active += 1;
        }
        if let Some(sim::Event::Strike { piece, attack }) = arena.events.first() {
            let piece_ref = &arena.world.pieces[0];
            let kind = match (*attack, piece_ref.shape) {
                (AttackKind::AnkleGrab, Shape::Hand) => Short::HandGrab,
                (AttackKind::Trip, Shape::Sleeve) => Short::SleeveTrip,
                _ => panic!("wrong attack"),
            };
            assert_eq!(t, d);
            assert_eq!(struck_key, None);
            struck_key = Some(Key {
                piece: *piece,
                target: piece_ref.target,
                wind: arena.wind[0],
                kind,
                ..k
            });
        }
        reference.world.pieces.clone_from(&arena.world.pieces);
        let mut damaged = [false; MAX_PLAYERS];
        let mut original = [false; MAX_PLAYERS];
        let old_len = arena.holds.len();
        arena.resolve_hits(&mut damaged);
        reference.resolve_hits(&mut original);
        assert_eq!(arena.extra[0].struck, reference.extra[0].struck);
        assert_eq!(
            arena.world.players[..idx],
            reference.world.players[..idx],
            "all unaffected players match release on tick {t}"
        );
        assert_eq!(damaged[..idx], original[..idx]);
        if !p.cancel && t == d {
            assert!(!damaged[0]);
            assert_eq!(arena.extra[0].struck as usize, (1 << n) - 1);
        }
        let contact = |result| Some(Physical { key: k, result });
        let physical = if p.cancel && t == d {
            contact(Contact::Cancelled)
        } else if arena.holds.len() > old_len {
            let saved = arena.holds.last().unwrap();
            assert_eq!(saved.key, k);
            assert_eq!(saved.tick, t);
            assert_eq!(saved.id, k.piece);
            assert_eq!(saved.attack, k.kind.attack());
            assert_eq!(saved.k, idx);
            assert_eq!(arena.holds.len(), 1);
            Some(Physical {
                key: saved.key,
                result: Contact::WouldHurt,
            })
        } else if arena
            .events
            .iter()
            .any(|e| matches!(*e,sim::Event::Dodge{player,piece} if player==p.seat && piece==k.piece))
        {
            contact(if arena.world.players[idx].shield > 0. {
                Contact::Shielded
            } else {
                Contact::LowCleared
            })
        } else {
            None
        };
        if t == d {
            baseline_jump = reference
                .events
                .iter()
                .any(|e| matches!(*e,sim::Event::Dodge{player,piece} if player==p.seat && piece==k.piece))
                && !p.shaded
                && clear(&reference.world.players[idx], k);
        }
        let low = clear(&arena.world.players[idx], k);
        if let Some(outcome) = w.step(now, physical, low, false, &mut budget) {
            terminal += 1;
            match outcome {
                Outcome::Hurt { contact, at, .. } => {
                    let h = arena.holds.pop().unwrap();
                    assert_eq!((h.key, h.tick, at), (k, contact, t));
                    arena.apply(h, &mut damaged);
                    assert!(damaged[idx]);
                    assert_eq!(
                        arena.world.players[idx].balance,
                        if k.kind == Short::HandGrab { 2 } else { 3 }
                    );
                    assert!(arena.events.iter().any(|e|matches!(*e,
                        sim::Event::Hurt{player,piece,..}|sim::Event::Tripped{player,piece} if player==p.seat && piece==k.piece)));
                    hurts += 1;
                }
                Outcome::Recovered { contact, at, .. } => {
                    let h = arena.holds.pop().unwrap();
                    assert_eq!((h.key, h.tick, at), (k, contact, t));
                    assert!(low);
                    assert!(!damaged[idx]);
                }
                Outcome::Withdraw(_) => {
                    arena.holds.clear();
                }
                _ => assert!(arena.holds.is_empty()),
            }
        }
    }
    assert!(arena.holds.is_empty());
    assert_eq!(hurts, u32::from(matches!(w.outcome(), Some(Outcome::Hurt { .. }))));
    assert_eq!(terminal, 1, "an irreversible physical consequence has one owner");
    Trace {
        first_report: report,
        poll: response,
        used,
        baseline_used,
        baseline_jump,
        applied,
        outcome: w.outcome().expect("bounded"),
        cost: budget.ticks,
        deadline: d,
        active,
        actionable,
        no_earlier_action,
        issued_key: k,
        struck_key,
        elapsed_since_report_sufficient: report.is_some_and(|r| d.saturating_sub(r) >= 20),
    }
}

fn require_pair(p: Plan, answer: &Trace, idle: &Trace) {
    assert_eq!(answer.first_report, idle.first_report);
    assert_eq!(answer.issued_key, idle.issued_key);
    assert_eq!(answer.struck_key, Some(answer.issued_key));
    assert_eq!(idle.struck_key, Some(answer.issued_key));
    assert_eq!((answer.active, idle.active), (9, 9));
    assert_eq!(answer.poll, idle.poll);
    assert!(answer.poll.unwrap() >= p.draw + 198);
    assert_eq!((answer.applied, idle.applied), (1, 0));
    assert!(answer.actionable && idle.actionable && answer.no_earlier_action && idle.no_earlier_action);
    let (a, u) = match answer.outcome {
        Outcome::Jump { contact, used } => (contact, used),
        Outcome::Recovered { contact, at, used } => {
            assert_eq!(contact, answer.deadline);
            (at, used)
        }
        _ => panic!("missing named jump {answer:?}"),
    };
    assert_eq!(Some(u), answer.used);
    assert_eq!(Some(u), idle.used);
    assert_eq!(a, answer.deadline.max(u + 3));
    assert_eq!(
        idle.outcome,
        Outcome::Hurt {
            contact: answer.deadline,
            at: a,
            used: u
        }
    );
}

#[test]
fn checked_jump_window_and_roll_start_use_released_code() {
    let mut s = sim::standing();
    let k = key(1, Short::HandGrab);
    let mut clears = vec![];
    for i in 0..=45 {
        sim::advance(
            &mut s,
            if i == 0 {
                slot(10, Some(Action::Jump)).input()
            } else {
                PlayerInput::default()
            },
            1,
        );
        if clear(&s, k) {
            clears.push(i);
        }
    }
    assert_eq!(clears, (3..=34).collect::<Vec<u32>>());
    let mut s = sim::standing();
    sim::advance(&mut s, slot(10, Some(Action::Roll)).input(), 1);
    assert!(sim::clears(&s, AttackKind::Swat, Band::High, Place::Fair));
    assert!(!clear(&s, k));
}
#[test]
fn uplink_gap_and_healthy_control() {
    for p in [Plan::uplink_gap(), Plan::healthy()] {
        let (a, b) = (drive(p, true), drive(p, false));
        println!(
            "draw={:.1} report={} poll={:.1} baseline_use={} trial_use={} contact={} jump={:?} idle={:?}",
            p.draw as f64 / 10.0,
            a.first_report.unwrap(),
            a.poll.unwrap() as f64 / 10.0,
            a.baseline_used.unwrap(),
            a.used.unwrap(),
            a.deadline,
            a.outcome,
            b.outcome,
        );
        require_pair(p, &a, &b);
        if p.loss.is_some() {
            assert_eq!(
                (a.first_report, a.poll, a.baseline_used, a.used),
                (Some(21), Some(331), Some(64), Some(64))
            );
            assert!(a.elapsed_since_report_sufficient && !a.baseline_jump);
            assert_eq!(
                a.outcome,
                Outcome::Recovered {
                    contact: 44,
                    at: 67,
                    used: 64
                }
            );
            assert_eq!(a.cost, 23);
        } else {
            assert_eq!((a.baseline_used, a.used), (Some(36), Some(36)));
            assert!(a.baseline_jump);
            assert_eq!(a.cost, 0);
            assert_eq!(a.outcome, Outcome::Jump { contact: 44, used: 36 });
        }
    }
}
#[test]
fn no_disappearing_attacks_or_hidden_damage_credited() {
    let p = Plan::healthy();
    for response in [false, true] {
        let c = drive(Plan { cancel: true, ..p }, response);
        assert_eq!((c.struck_key, c.active, c.outcome), (None, 0, Outcome::Cancelled));
        let s = drive(Plan { shaded: true, ..p }, response);
        assert_eq!(s.outcome, Outcome::OrdinaryDefense);
    }
}
#[test]
fn missing_reports_and_unrecoverable_bursts_do_not_create_a_response() {
    for p in [
        Plan {
            stall: Some((24, 39)),
            ..Plan::uplink_gap()
        },
        Plan {
            ack: false,
            ..Plan::healthy()
        },
        Plan {
            loss: Some((31, 89)),
            ..Plan::uplink_gap()
        },
    ] {
        let idle = drive(p, false);
        assert_eq!(idle.used, None);
        assert_eq!(idle.outcome, Outcome::Withdraw(Cause::Expired));
    }
}

#[test]
fn independent_matrix() {
    // Synthetic one-way schedules span smooth to over-budget links at two polling rates.
    let profiles = [
        ("near", 25, 12_000, None),
        ("local", 56, 35_000, None),
        ("sloping", 83, 69_000, None),
        ("slow", 114, 103_000, None),
        ("late picture", 167, 79_000, None),
        ("short loss", 95, 85_000, Some((29, 36))),
        ("burst", 121, 99_000, Some((30, 46))),
        ("long burst", 143, 118_000, Some((32, 54))),
        ("over budget", 137, 112_000, Some((32, 68))),
    ];
    for cap in [12, 17] {
        let mut tally = [0usize; 5]; // total, release, ordinary, recovered, withdrawn
        let mut cost = 0u32;
        let mut maximum = 0u32;
        for (label, draw, up_us, loss) in profiles {
            for kind in [Short::HandGrab, Short::SleeveTrip] {
                for seat in 1..=3 {
                    for poll_interval in [1, 2] {
                        let p = Plan {
                            draw,
                            up_us,
                            loss,
                            kind,
                            seat,
                            cap,
                            poll_interval,
                            ..Plan::healthy()
                        };
                        let (a, b) = (drive(p, true), drive(p, false));
                        tally[0] += 1;
                        tally[1] += a.baseline_jump as usize;
                        match a.outcome {
                            Outcome::Jump { .. } => {
                                tally[2] += 1;
                                require_pair(p, &a, &b);
                            }
                            Outcome::Recovered { .. } => {
                                tally[3] += 1;
                                require_pair(p, &a, &b);
                            }
                            Outcome::Withdraw(Cause::Expired) => {
                                assert_eq!(b.outcome, a.outcome);
                                tally[4] += 1;
                            }
                            bad => panic!("profile={label} cap={cap} polling={poll_interval} {bad:?}"),
                        }
                        assert_eq!(a.cost, b.cost);
                        assert!(a.cost <= GRACE_TICKS);
                        cost += a.cost;
                        maximum = maximum.max(a.cost);
                        if matches!(label, "near" | "local") {
                            assert!(a.baseline_jump);
                            assert_eq!(a.cost, 0);
                        }
                        if label == "over budget" {
                            assert_eq!(a.outcome, Outcome::Withdraw(Cause::Expired));
                        }
                    }
                }
            }
        }
        let [pairs, baseline, ordinary, recovered, withdrawn] = tally;
        println!(
            "cap={cap} pairs={pairs} baseline={baseline} ordinary={ordinary} recovered={recovered} \
             withdrawn={withdrawn} total_wait_ticks={cost} max_wait={maximum}"
        );
        assert_eq!(
            tally,
            match cap {
                12 => [108, 36, 36, 48, 24],
                17 => [108, 48, 48, 48, 12],
                _ => unreachable!(),
            }
        );
        assert_eq!(tally[1], tally[2]);
        assert!(tally[2] + tally[3] > tally[1]);
        assert_eq!(tally[2] + tally[3] + tally[4], 108);
    }
}

#[test]
fn latest_eligible_ingress_and_same_tick_are_explicit() {
    for (draw, resume, at, answer) in [
        (122, 34, 41, 44),
        (132, 35, 42, 45),
        (132, 37, 44, 47),
        (132, 58, 65, 68),
    ] {
        let p = Plan {
            draw,
            loss: Some((32, resume)),
            ..Plan::uplink_gap()
        };
        let (a, b) = (drive(p, true), drive(p, false));
        require_pair(p, &a, &b);
        assert_eq!(a.used, Some(at));
        assert_eq!(
            b.outcome,
            Outcome::Hurt {
                contact: 44,
                at: answer,
                used: at
            }
        );
    }
    let a = drive(
        Plan {
            loss: Some((33, 59)),
            ..Plan::uplink_gap()
        },
        true,
    );
    assert_eq!(a.outcome, Outcome::Withdraw(Cause::Expired));
}

#[test]
fn stale_confirmation_never_buys_extension() {
    let (mut ordinary, mut bounded) = (late::Late::default(), late::Late::default());
    let mut gate = AckPace::default();
    let mut frozen_last = 0;
    let mut observed = 0;
    let mut max_after_stop = 0;
    let mut raw = 0;
    for t in 4..=2400 {
        let tag = (t - 4).min(96);
        raw = ordinary.next(Some(tag), t);
        let now = gate.next(t, Some(tag), Some(t - 4), true, |x, n| {
            observed += usize::from(x.is_some());
            bounded.next(x, n)
        });
        if t == 100 {
            frozen_last = now;
        }
        if t > 100 {
            max_after_stop = max_after_stop.max(now);
        }
        if t > 126 {
            assert_eq!(now, 0);
        }
    }
    println!(
        "acknowledgements stopped at tick 100, baseline={raw}, \
         trial_before={frozen_last}, trial_peak_after={max_after_stop}, fresh_samples_after={}",
        observed - 97,
    );
    assert_eq!(raw, 12);
    assert_eq!(observed, 97);
    assert_eq!(max_after_stop, frozen_last);
    assert_eq!(
        gate.next(2401, Some(2397), Some(2397), true, |x, n| bounded.next(x, n)),
        4
    );
    for (ack, have, live) in [
        (2400, 2402, true),
        (2400, 2400, false),
        (2500, 2500, true),
        (2397, 2397, true),
    ] {
        gate.next(2402, Some(ack), Some(have), live, |_, _| {
            panic!("untrusted observation")
        });
    }
}

#[test]
fn receipt_is_immutable_and_cannot_be_backdated() {
    let key = key(1, Short::SleeveTrip);
    let mut w = demand(1, key.kind);
    let s = Seal {
        key,
        slot: slot(42, None),
    };
    let now = moment(38);
    assert_eq!(w.receive(now, s), Ingest::Ignore);
    w.presented(key, false);
    assert_eq!(w.receive(now, s), Ingest::Ignore);
    w.presented(key, true);
    let invalid = [
        Key { generation: 12, ..key },
        Key { seat: 2, ..key },
        Key { piece: 2, ..key },
        Key { wind: 1, ..key },
        Key {
            kind: Short::HandGrab,
            ..key
        },
        Key { target: 2, ..key },
        Key { token: 99, ..key },
    ];
    for wrong in invalid {
        assert_eq!(w.receive(now, Seal { key: wrong, ..s }), Ingest::Ignore);
    }
    assert_eq!(
        w.receive(
            now,
            Seal {
                slot: Slot { epoch: 8, ..s.slot },
                ..s
            }
        ),
        Ingest::Ignore
    );
    assert_eq!(w.receive(now, s), Ingest::New);
    assert_eq!(w.receive(now, s), Ingest::Repeat);
    let revised = Seal {
        slot: slot(42, Some(Action::Jump)),
        ..s
    };
    assert_eq!(w.receive(now, revised), Ingest::Fault);
    let at = moment(44);
    let h = Some(Physical {
        key,
        result: Contact::WouldHurt,
    });
    assert_eq!(
        w.step(at, h, false, false, &mut Budget::default()),
        Some(Outcome::Withdraw(Cause::Conflict))
    );
    assert_eq!(w.step(at, h, false, false, &mut Budget::default()), None);
    let mut w = demand(1, key.kind);
    w.presented(key, true);
    assert_eq!(w.receive(now, s), Ingest::New);
    w.used(moment(34), s.slot, &sim::standing(), true, false);
    assert_eq!(
        w.step(at, h, false, false, &mut Budget::default()),
        Some(Outcome::Withdraw(Cause::Clock))
    );
}
#[test]
fn presentation_time_is_local_and_never_inferred_from_tick_counts() {
    let k = key(1, Short::HandGrab);
    let mut c = Capture::new(k);
    let d = 1_111_111_111_111u64;
    c.draw_complete(Key { token: 200, ..k }, d);
    assert_eq!(c.poll(d + 900_000, slot(1, None), true), None);
    c.draw_complete(k, d);
    for i in 1..=10 {
        assert_eq!(c.poll(d + i * 32_999, slot(i as u32, None), true), None);
    }
    let first = c.poll(d + 330_000, slot(11, Some(Action::Jump)), true).unwrap();
    assert_eq!(c.poll(d + 900_000, slot(47, None), false), Some(first));
    let mut c = Capture::new(k);
    c.draw_complete(k, d);
    for i in 1..=6 {
        assert_eq!(c.poll(d + i * 45_000, slot(i as u32, None), true), None);
    }
    // A freeze and a burst of predictor catch-up do not create opportunity.
    for i in 7..=20 {
        assert_eq!(c.poll(d + 390_000, slot(i, None), true), None);
    }
    c.draw_complete(k, d + 400_000);
    for i in 1..=10 {
        assert_eq!(c.poll(d + 400_000 + i * 30_000, slot(20 + i as u32, None), true), None);
    }
    assert_eq!(
        c.poll(d + 730_000, slot(31, None), true),
        Some(Seal {
            key: k,
            slot: slot(31, None)
        })
    );
    let mut w = demand(1, k.kind);
    w.presented(k, true);
    let fast = Local { tick: 110, us: 329_999 };
    assert_eq!(w.receive(fast, first), Ingest::Fault);
}
#[test]
fn guessed_stale_and_unordered_inputs_never_certify() {
    let mut q = InputQueue::new();
    q.start(9);
    let mut log = Played::new(0);
    q.push(&delivered(9, 20, vec![]));
    for _ in 0..8 {
        assert_eq!(q.take_bound(&mut log, None).1, None);
    }
    // Missing sequence 21 was guessed. A sequence watermark on its own is insufficient.
    assert!(!q.used().unwrap().1);
    let jump = slot(21, Some(Action::Jump));
    q.push(&delivered(9, 28, vec![]));
    assert_eq!(q.take_bound(&mut log, Some(jump)).1, None);
    // A later real input was used. No inserting choices into the past.
    q.push(&delivered(
        9,
        29,
        vec![NumberedAction {
            seq: 21,
            num: 1,
            action: Action::Jump,
        }],
    ));
    let (late, receipt) = q.take_bound(&mut log, Some(jump));
    assert_eq!(late.action, Some(Action::Jump));
    assert_eq!(receipt, None);
    for _ in 0..3 {
        assert_eq!(q.take_bound(&mut log, Some(jump)).1, None);
    }
    let mut q = InputQueue::new();
    q.start(9);
    let mut log = Played::new(0);
    q.push(&delivered(
        9,
        100,
        vec![NumberedAction {
            seq: 12,
            num: 1,
            action: Action::Jump,
        }],
    ));
    let (actual, receipt) = q.take_bound(&mut log, Some(slot(12, Some(Action::Jump))));
    assert_eq!((actual.action, receipt), (None, None));
    assert!(!log.is_complete());
    let mut q = InputQueue::new();
    q.start(9);
    let mut log = Played::new(0);
    q.push(&delivered(
        9,
        100,
        vec![NumberedAction {
            seq: 98,
            num: 2,
            action: Action::Roll,
        }],
    ));
    let (_, receipt) = q.take_bound(&mut log, Some(slot(98, Some(Action::Jump))));
    assert_eq!(receipt, None);
    assert!(!log.is_complete());
}
#[test]
fn framing_rejects_contradictions_and_truncation() {
    let p = delivered(
        9,
        17,
        vec![NumberedAction {
            seq: 17,
            num: 1,
            action: Action::Jump,
        }],
    );
    let right = slot(17, Some(Action::Jump));
    let encoded = wire::write_bound(&p, &[(13, right), (21, right)]).unwrap();
    assert_eq!(encoded.len(), p.write().len() + 41);
    for i in 0..encoded.len() {
        assert!(wire::read_bound(&encoded[..i]).is_none());
    }
    let (_, r) = wire::read_bound(&encoded).unwrap();
    assert_eq!(r, [(13, right), (21, right)]);
    for wrong in [
        slot(17, None),
        slot(18, None),
        Slot { mv: [-6, 0], ..right },
        Slot { epoch: 0, ..right },
        Slot { before: 1, ..right },
    ] {
        assert!(wire::write_bound(&p, &[(13, wrong)]).is_none());
    }
    assert!(wire::write_bound(&p, &[(13, right), (13, right)]).is_none());
    assert!(wire::write_bound(&p, &[(13, right); 5]).is_none());
    for index in [0, 9, 18, 19] {
        let mut corrupt = encoded.clone();
        corrupt[index] = 254;
        assert!(wire::read_bound(&corrupt).is_none());
    }
}
#[test]
fn deferring_one_contact_leaves_a_second_attack_live() {
    let a = key(1, Short::HandGrab);
    let b = Key {
        piece: 418,
        token: 201,
        kind: Short::SleeveTrip,
        ..a
    };
    for matching in [true, false] {
        let mut arena = sim::ArenaCase::new(4, a, 17, vec![if matching { a } else { Key { wind: 21, ..a } }]);
        let other = sim::ArenaCase::new(4, b, 17, vec![]);
        arena.world.pieces.push(other.world.pieces[0].clone());
        arena.extra.push(other.extra[0].clone());
        arena.wind.push(0);
        for t in 1..=44 {
            arena.world.tick = t;
            arena.tick_piece(0);
            arena.tick_piece(1);
        }
        let mut hurt = [false; 4];
        arena.resolve_hits(&mut hurt);
        assert_eq!(hurt, [true; 4]);
        assert_eq!(arena.holds.len(), usize::from(matching));
        assert_eq!(arena.world.players[1].balance, if matching { 3 } else { 2 });
        assert_eq!(arena.world.players[0].balance, 2);
        assert_eq!(arena.world.players[2].balance, 2);
        assert_eq!(arena.world.players[3].balance, 2);
        if matching {
            assert!(arena.events.contains(&sim::Event::Tripped {
                player: 1,
                piece: b.piece
            }));
            let mut w = demand(1, Short::HandGrab);
            let result = w.step(
                moment(44),
                Some(Physical {
                    key: a,
                    result: Contact::WouldHurt,
                }),
                false,
                true,
                &mut Budget::default(),
            );
            assert_eq!(result, Some(Outcome::Superseded));
        }
        for i in 45..52 {
            arena.world.tick = i;
            arena.tick_piece(0);
            arena.tick_piece(1);
            let mut again = [false; 4];
            arena.resolve_hits(&mut again);
            assert_eq!(again, [false; 4]);
        }
    }
}
#[test]
fn catch_up_wall_time_and_hold_budget_are_both_bounded() {
    let k = key(1, Short::HandGrab);
    let mut b = Budget::default();
    let mut a = demand(1, k.kind);
    let mut other = demand(1, k.kind);
    for t in 44..=52 {
        for w in [&mut a, &mut other] {
            let contact = (t == 44).then_some(Physical {
                key: k,
                result: Contact::WouldHurt,
            });
            assert_eq!(w.step(moment(t), contact, false, false, &mut b), None);
        }
    }
    assert_eq!(b.ticks, 8, "charge overlapping holds once");
    let late = Local {
        tick: 53,
        us: moment(44).us + 400_001,
    };
    assert_eq!(
        a.step(late, None, false, false, &mut b),
        Some(Outcome::Withdraw(Cause::Expired))
    );
    let mut a = demand(1, k.kind);
    for t in 44..=68 {
        let now = Local {
            tick: t,
            us: moment(44).us,
        };
        let contact = (t == 44).then_some(Physical {
            key: k,
            result: Contact::WouldHurt,
        });
        let result = a.step(now, contact, false, false, &mut Budget::default());
        if t == 68 {
            assert_eq!(result, Some(Outcome::Withdraw(Cause::Expired)));
        } else {
            assert_eq!(result, None);
        }
    }
}
#[test]
fn recovery_does_not_recharge_on_reconnect() {
    let mut seat = Seat::new(10);
    let mut host = sim::standing();
    for n in 0..20 {
        let base = n * 50;
        seat.on_result(Outcome::Withdraw(Cause::Expired), moment(base));
        let generation = seat.generation;
        for i in 1..=50 {
            let input = if i == 2 {
                Slot {
                    before: n,
                    ..slot(n + 1, Some(Action::Jump))
                }
                .input()
            } else {
                PlayerInput::default()
            };
            assert_eq!(sim::advance(&mut host, input, 0), i == 2);
            let t = base + i;
            seat.recovery_step(
                moment(t),
                Some(t),
                if i < 3 { generation - 1 } else { generation },
                i >= 34,
            );
            if n == 0 && i < 34 {
                assert_eq!(seat.phase, Presence::CatchingUp);
            }
            if n == 0 && i == 34 {
                assert_eq!(seat.phase, Presence::Active);
            }
            assert!(!seat.scored());
        }
    }
    assert_eq!(host.last_action_num, 20);
    assert_eq!(seat.phase, Presence::Spectator);
    assert!(seat.bank.ticks > 600 || seat.bank.us > 10_000_000);
    let mut other = Seat::new(12);
    other.on_result(Outcome::Withdraw(Cause::Conflict), moment(10));
    assert_eq!(other.phase, Presence::Spectator);
    assert_eq!(other.recovery_step(moment(60), Some(60), 12, true), Presence::Spectator);
}
#[test]
fn strict_policy_rejects_an_uncommitted_choice_at_impact() {
    let k = key(1, Short::HandGrab);
    let mut w = Window::new(k, 9, moment(0), Policy::CommitByContact).unwrap();
    w.presented(k, true);
    let mut b = Budget::default();
    let h = Some(Physical {
        key: k,
        result: Contact::WouldHurt,
    });
    let at = moment(44);
    let out = w.step(at, h, false, false, &mut b);
    assert_eq!(out, Some(Outcome::Withdraw(Cause::Uncommitted)));
    let answer = Seal {
        key: k,
        slot: slot(100, Some(Action::Jump)),
    };
    assert_eq!(w.receive(moment(45), answer), Ingest::Ignore);
    assert_eq!(w.ticket(), None);
    let mut w = Window::new(k, 9, moment(0), Policy::CommitByContact).unwrap();
    w.presented(k, true);
    assert_eq!(w.receive(at, answer), Ingest::New);
    assert_eq!(w.step(at, h, false, false, &mut b), None);
    w.used(moment(45), answer.slot, &sim::standing(), true, true);
    assert_eq!(
        w.step(moment(48), None, true, false, &mut b),
        Some(Outcome::Recovered {
            contact: 44,
            at: 48,
            used: 45
        })
    );
    assert!(b.assisted);
}

#[test]
fn active_stance_and_same_tick_recovery_differ() {
    let k = key(1, Short::HandGrab);
    for (t, can_jump) in [(0.05, false), (0.391, true)] {
        let mut actor = sim::standing();
        actor.stance = Stance::Slash {
            swing: Swing::Left,
            t,
            centre: 0.,
        };
        let before = actor.clone();
        let s = slot(30, Some(Action::Jump));
        let mut w = demand(1, k.kind);
        w.presented(k, true);
        let now = moment(41);
        w.receive(now, Seal { key: k, slot: s });
        let (free, jumped) = sim::advance_traced(&mut actor, s.input(), 1);
        assert_eq!((free, jumped), (can_jump, can_jump));
        w.used(now, s, &before, free, jumped);
        for _ in 0..3 {
            sim::advance(&mut actor, PlayerInput::default(), 1);
        }
        let low = clear(&actor, k);
        let h = Some(Physical {
            key: k,
            result: if low { Contact::LowCleared } else { Contact::WouldHurt },
        });
        let result = w.step(moment(44), h, low, false, &mut Budget::default());
        assert_eq!(
            result,
            Some(if can_jump {
                Outcome::Jump { contact: 44, used: 41 }
            } else {
                Outcome::Withdraw(Cause::Occupied)
            })
        );
    }
}

#[test]
fn twenty_four_distinct_delays_do_not_exhaust_a_count() {
    let mut seat = Seat::new(11);
    for n in 0..24u32 {
        let k = Key {
            wind: n * 80,
            token: n as u64 + 22,
            ..key(1, Short::HandGrab)
        };
        let mut w = Window::new(k, 9, moment(k.wind), Policy::Assisted).unwrap();
        w.presented(k, true);
        let s = slot(100 + n, None);
        for dt in 44..=67 {
            let now = moment(k.wind + dt);
            if dt == 64 {
                w.receive(now, Seal { key: k, slot: s });
                w.used(now, s, &sim::standing(), true, false);
            }
            let h = (dt == 44).then_some(Physical {
                key: k,
                result: Contact::WouldHurt,
            });
            if let Some(out) = w.step(now, h, false, false, &mut seat.bank) {
                assert_eq!(
                    out,
                    Outcome::Hurt {
                        contact: k.wind + 44,
                        used: k.wind + 64,
                        at: k.wind + 67
                    }
                );
                seat.on_result(out, now);
            }
        }
        assert_eq!(seat.phase, Presence::Active);
        assert!(!seat.scored(), "post-contact choice cannot earn a record");
    }
    assert_eq!(seat.bank.ticks, 552);
}
#[test]
fn a_missing_slot_or_a_slot_without_a_real_jump_does_not_earn_a_dodge() {
    let k = key(1, Short::SleeveTrip);
    let h = Some(Physical {
        key: k,
        result: Contact::WouldHurt,
    });
    let mut w = demand(1, k.kind);
    w.presented(k, true);
    let s = slot(100, Some(Action::Jump));
    assert_eq!(w.receive(moment(42), Seal { key: k, slot: s }), Ingest::New);
    w.used(moment(42), s, &sim::standing(), true, false);
    assert_eq!(
        w.step(moment(44), h, false, false, &mut Budget::default()),
        Some(Outcome::Withdraw(Cause::ActionMismatch))
    );
    let mut w = demand(1, k.kind);
    let wrong = Physical {
        key: Key { piece: 119, ..k },
        result: Contact::LowCleared,
    };
    assert_eq!(
        w.step(moment(44), Some(wrong), true, false, &mut Budget::default()),
        Some(Outcome::Withdraw(Cause::Identity))
    );
    let mut w = demand(1, k.kind);
    assert_eq!(
        w.step(
            moment(52),
            Some(Physical {
                key: k,
                result: Contact::NoContact
            }),
            false,
            false,
            &mut Budget::default()
        ),
        Some(Outcome::NoContact)
    );
}

#[test]
fn distinguish_guest_freeze_from_packet_loss() {
    // A radio outage can conceal a real poll. A frozen guest cannot poll.
    // Keep the presentation time, return delay, and missing interval identical.
    let link = Plan::uplink_gap();
    let device = Plan {
        stall: link.loss,
        loss: None,
        ..link
    };
    let recovered = drive(link, true);
    let frozen = drive(device, true);
    assert_eq!(recovered.first_report, frozen.first_report);
    assert_eq!(recovered.poll, Some(331));
    assert_eq!(frozen.poll, Some(571));
    assert_eq!(recovered.used, Some(64));
    assert_eq!(frozen.used, None);
    assert!(matches!(recovered.outcome, Outcome::Recovered { .. }));
    assert_eq!(frozen.outcome, Outcome::Withdraw(Cause::Expired));
}
