//! Which rule for longer wind-ups is fairest to a partner on a poor link, and what it costs everybody else.
//!
//! The same staged attacks as in the tables beside this, over the same links and over some like the internet's, by each [`Pace`]. An attack counts as
//! fair if it hurts whoever stands still, and if somebody who sets off [`ANSWER`] after it shows on their own screen, or later, still gets away.
//!
//! `SEV_NET_SEEDS=60 cargo test --release -p sev-net fair:: -- --nocapture --test-threads=1` prints the tables.

use super::*;
use sev_sim::bot::Bot;
use sev_sim::tune::{LATE_MOST, NEED_MOST};
use sev_sim::TICK_HZ;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Seconds from the first picture of an attack to the thumb going down: what `docs/network-fairness.md` asks for.
const ANSWER: f64 = 0.330;

const PACES: [(Pace, &str); 5] = [
    (Pace::Flat, "released: flat, 12 at most"),
    (Pace::FlatShort, "flat, 17 for grab and trip"),
    (Pace::Missing, "what is missing, by the mean"),
    (Pace::Proven, "what is missing, until seen"),
    (Pace::ProvenUrgent, "the same, snapshot at once"),
];

const fn internet(name: &'static str, way: f64, jitter: f64, loss: f64) -> Radio {
    Radio {
        name,
        weather: Weather {
            latency: way,
            jitter,
            loss,
            twice: 0.0,
            rate: 0.0,
        },
        carrier: Carrier::Wifi,
        pieces: 0,
    }
}

const NET_80: Radio = internet("internet, 80 ms round trip", 0.04, 0.01, 0.005);
const NET_150: Radio = internet("internet, 150 ms", 0.075, 0.02, 0.01);
const NET_220: Radio = internet("internet, 220 ms", 0.11, 0.03, 0.02);
const NET_300: Radio = internet("internet, 300 ms", 0.15, 0.04, 0.02);

/// The rules were tried out on the seeds from 1 and from 1001 on. What is printed is measured on others.
const FIRST: u64 = 2001;

/// One attack over one link by one rule. Times are in seconds, from the first picture of it to the last moment to set off.
struct Case {
    host: f64,
    /// `None` if no input at all would have been in time.
    partner: Option<f64>,
    /// Ticks that it wound up longer.
    more: u32,
}

impl Case {
    fn fair(&self) -> bool {
        self.partner.is_some_and(|p| p >= ANSWER - 1e-3)
    }
}

/// `fade`: nothing gets through for so many seconds, from some moment in the fifth of a second before the wind-up to the fifth after it began.
fn case(radio: &Radio, who: &Attacker, seed: u64, pace: Pace, fade: f64) -> Case {
    let plan = Plan::new(who, seed, 0);
    PACE.set(pace);
    let from = plan.tick + 1 + Dice(seed ^ 0xfade).below(25) as u32 - 12;
    FADE.set((fade > 0.0).then_some((from, fade)));
    let alone = played(&plan, None);
    let still = watched(radio, &plan, None, true);
    let (log, looks) = (&still.log, &still.looks);
    let what = || format!("{}, {}, {pace:?}, seed {seed}", radio.name, who.name);
    assert!(alone.hurt.is_some(), "{}: nobody is hurt", what());
    let hurt = log.hurt.unwrap_or_else(|| panic!("{}: spared", what()));
    assert_eq!(log.wound, Some(plan.tick + 1));
    let wind = |log: &Log| log.struck.unwrap() - log.wound.unwrap();
    let more = wind(log).checked_sub(wind(&alone)).expect("never shorter");
    let most = if pace == Pace::Flat {
        LATE_MOST as u32
    } else {
        NEED_MOST
    };
    assert!(more <= most, "{}: {more} ticks", what());
    let ways = WAYS.into_iter().filter(|w| w.is_one(&plan));
    let host = ways
        .clone()
        .filter_map(|way| host_warning(&plan, &alone, way));
    let host = host.max().map_or(0.0, |k| (k as f32 * DT) as f64);
    let shown = still.shown.map(|n| looks[n].time);
    let first = looks.iter().position(|l| l.counts > plan.tick + 4);
    let last = looks.iter().position(|l| l.counts > hurt);
    let partner = shown.zip(first.zip(last)).and_then(|(shown, (lo, hi))| {
        let latest = ways.filter_map(|way| {
            let safe = |i: usize| {
                let run = watched(radio, &plan, Some((still.first + i, way)), false);
                run.log.hurt.is_none()
            };
            last_safe(way != Way::Jump, lo, hi, safe)
        });
        latest.max().map(|i| looks[i].time - shown)
    });
    FADE.set(None);
    PACE.set(sev_sim::tune::PACE);
    Case {
        host,
        partner,
        more,
    }
}

/// All of `jobs`, on as many threads as there are cores, in order.
fn spread_out<J: Sync, R: Send>(jobs: &[J], one: impl Fn(&J) -> R + Sync) -> Vec<R> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores.min(jobs.len()) {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(n) else { break };
                let found = one(job);
                done.lock().unwrap().push((n, found));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// What one rule does over one link.
struct Row {
    fair: f64,
    more: f64,
    /// Of each of [`ATTACKERS`], how many were fair.
    kinds: Vec<usize>,
}

/// Every rule over these links, each with a fade as long as that. By link and by rule, in the order of [`PACES`].
fn compare(links: &[(Radio, f64)]) -> Vec<Vec<Row>> {
    let seeds = seeds(FIRST);
    let raw = std::env::var("SEV_WARNING_RAW").is_ok();
    let mut jobs = Vec::new();
    for link in links {
        for (pace, _) in PACES {
            for who in &ATTACKERS {
                jobs.extend(seeds.clone().map(|seed| (link, pace, who, seed)));
            }
        }
    }
    let cases = spread_out(&jobs, |((radio, fade), pace, who, seed)| {
        case(radio, who, *seed, *pace, *fade)
    });
    let each = seeds.count();
    let mut cases = cases.chunks(each * ATTACKERS.len());
    let mut rows = Vec::new();
    for (radio, fade) in links {
        let name = match fade {
            0.0 => radio.name.to_string(),
            _ => format!("{}, {:.0} ms without a word", radio.name, fade * 1000.0),
        };
        println!("\n## {name}: {each} of each");
        let mut columns = vec![
            "Rule",
            "Fair, of 100",
            "Least warning, s",
            "Longer by, ticks: mean",
            "most",
        ];
        columns.extend(ATTACKERS.iter().map(|who| who.name));
        head(&columns);
        let mut of_link = Vec::new();
        for (pace, rule) in PACES {
            let all = cases.next().unwrap();
            // Where the host itself has no time for it, a partner is owed none.
            let share = |some: &[Case]| {
                let could = some.iter().filter(|c| c.host >= ANSWER - 1e-3);
                hundredth(could.clone().filter(|c| c.fair()).count(), could.count())
            };
            let mean =
                |some: &[Case]| some.iter().map(|c| c.more as f64).sum::<f64>() / some.len() as f64;
            let least = all.iter().map(|c| c.partner.unwrap_or(0.0));
            let least = least.fold(f64::MAX, f64::min);
            let most = all.iter().map(|c| c.more).max().unwrap();
            let by_kind = all.chunks(each);
            let kinds: Vec<_> = by_kind
                .map(|some| format!("{:.0} (+{:.1})", share(some), mean(some)))
                .collect();
            println!(
                "| {rule} | {:.1} | {least:.3} | {:.1} | {most} | {} |",
                share(all),
                mean(all),
                kinds.join(" | ")
            );
            if raw {
                for (n, c) in all.iter().enumerate() {
                    let who = ATTACKERS[n / each].name;
                    println!(
                        "raw|{name}|{pace:?}|{who}|{}|{:.3}|{:?}|{}",
                        n % each + 1,
                        c.host,
                        c.partner,
                        c.more
                    );
                }
            }
            of_link.push(Row {
                fair: share(all),
                more: mean(all),
                kinds: all
                    .chunks(each)
                    .map(|some| some.iter().filter(|c| c.fair()).count())
                    .collect(),
            });
        }
        rows.push(of_link);
    }
    rows
}

/// Where a rule comes among [`PACES`].
fn at(pace: Pace) -> usize {
    PACES.iter().position(|p| p.0 == pace).unwrap()
}

/// Waiting until it is seen is no less fair than the released rule, and winds up less on average. Nor does an average hide an attack that is worse for
/// it: of none of them does it lose more than one in twenty.
fn holds(rows: &[Vec<Row>]) {
    let few = (seeds(FIRST).count() / 20).max(1);
    for (n, row) in rows.iter().enumerate() {
        let (now, new) = (&row[at(Pace::Flat)], &row[at(Pace::Proven)]);
        assert!(new.fair >= now.fair, "link {n}: {} of 100", new.fair);
        assert!(new.more < now.more, "link {n}: {} ticks", new.more);
        for (who, (now, new)) in ATTACKERS.iter().zip(now.kinds.iter().zip(&new.kinds)) {
            assert!(new + few >= *now, "link {n}, {}: {new}, {now}", who.name);
        }
    }
}

#[test]
fn fair_over_the_links_there_are() {
    holds(&compare(
        &[GOOD_WIFI, BLUETOOTH, BAD_WIFI, POOR_BLUETOOTH].map(|r| (r, 0.0)),
    ));
}

#[test]
fn fair_over_links_like_the_internets() {
    holds(&compare(
        &[NET_80, NET_150, NET_220, NET_300].map(|r| (r, 0.0)),
    ));
}

/// A link that is good but for a moment.
#[test]
fn fair_through_a_short_silence() {
    holds(&compare(&[
        (GOOD_WIFI, 0.1),
        (GOOD_WIFI, 0.2),
        (NET_80, 0.2),
    ]));
}

/// How many ticks before the strike somebody has to set off, by the best way out: on the host, with nobody late.
#[test]
fn what_it_takes_to_get_away() {
    head(&[
        "Attack",
        "Wind-up, ticks",
        "Set off so many ticks before the strike: median / nine in ten / most",
    ]);
    for who in ATTACKERS.iter().chain(&HOST_ONLY) {
        let mut wind = 0;
        let before = seeds(FIRST).filter_map(|seed| {
            let plan = Plan::new(who, seed, 0);
            let alone = played(&plan, None);
            wind = alone.struck? - alone.wound?;
            let ways = WAYS.into_iter().filter(|w| w.is_one(&plan));
            let best = ways.filter_map(|way| host_warning(&plan, &alone, way));
            Some(wind as f64 - best.max()? as f64)
        });
        let before = cell(spread(before), 0);
        println!("| {} | {wind} | {before} |", who.name);
    }
}

/// How many attacks there were in one night and by how many ticks they were longer in all: on the player who is late, and on the three others.
#[derive(Default)]
struct Cost {
    on: [(u32, u32); 2],
    unknown: u32,
}

/// A minute of four thumbs in a crowd. One plays on the host, two are `near` ticks late and one is `late`, or silent if that is `None`.
fn night(seed: u64, pace: Pace, near: u32, late: Option<u32>, usual: &Usual) -> Cost {
    let mut sim = Sim::new(RunConfig {
        seed,
        players: 4,
        ..config(Scenario::Stress)
    });
    sim.set_pace(pace);
    let mut thumbs: Vec<_> = (0..4).map(|k| Bot::new(k, seed + k as u64, 3)).collect();
    let mut cost = Cost::default();
    let mut wound: std::collections::BTreeMap<PieceId, (u32, u8)> = Default::default();
    for _ in 0..60 * TICK_HZ {
        let tick = sim.world().tick + 1;
        for (k, late) in [(1, Some(near)), (2, Some(near)), (3, late)] {
            // Snapshots leave every second tick. Whoever is silent has been for long: the released rule takes them to be as late as it takes anybody.
            let seen = late.and_then(|l| tick.checked_sub(l)).map(|s| s / 2 * 2);
            let sight = seen.zip(late).map(|(seen, late)| Sight {
                seen,
                late: late as u8,
            });
            let late = late.unwrap_or(30) as u8;
            sim.set_late(k, late);
            sim.set_sight(k, late, sight);
        }
        let inputs: Vec<_> = thumbs.iter_mut().map(|b| b.input(sim.world())).collect();
        for p in &mut sim.world_mut().players {
            p.balance = p.balance.max(2);
        }
        sim.step(&inputs);
        for p in &sim.world().pieces {
            match p.mind {
                Mind::WindUp { total, .. } => {
                    wound.insert(p.id, ((total * TICK_HZ as f32).round() as u32, p.target));
                }
                Mind::Strike { attack, t: 0.0, .. } => {
                    let Some((took, target)) = wound.remove(&p.id) else {
                        continue;
                    };
                    let kind = format!("{:?}", (attack, p.kind, p.shape));
                    let Some(usual) = usual.get(&kind) else {
                        cost.unknown += 1;
                        continue;
                    };
                    let on = &mut cost.on[(target != 3) as usize];
                    (on.0, on.1) = (on.0 + 1, on.1 + took - *usual as u32);
                }
                _ => {
                    wound.remove(&p.id);
                }
            }
        }
    }
    cost
}

type Usual = std::collections::BTreeMap<String, i32>;

/// What everybody else pays for one friend on a poor link: by the rules alone, with four in a crowd.
#[test]
fn what_a_poor_link_costs_the_others() {
    let usual = super::super::late::winds();
    let seeds = seeds(FIRST);
    for near in [4, 8] {
        for late in [Some(near), Some(12), Some(17), Some(22), None] {
            match late {
                Some(late) => println!("\n## one {late} ticks late, two {near}, one on the host"),
                None => println!("\n## one silent, two {near} ticks late, one on the host"),
            }
            head(&[
                "Rule",
                "Attacks on the late one: longer by, ticks",
                "On the others",
            ]);
            let jobs: Vec<_> = PACES
                .iter()
                .flat_map(|p| seeds.clone().map(move |seed| (p.0, seed)))
                .collect();
            let nights = spread_out(&jobs, |(pace, seed)| {
                night(*seed, *pace, near, late, &usual)
            });
            let mut others = Vec::new();
            for (some, (_, rule)) in nights.chunks(seeds.clone().count()).zip(PACES) {
                let mean = |k: usize| {
                    let all = some
                        .iter()
                        .fold((0, 0), |a, c| (a.0 + c.on[k].0, a.1 + c.on[k].1));
                    (all.1 as f64 / all.0 as f64, all.0)
                };
                let ((late, n), (rest, m)) = (mean(0), mean(1));
                let unknown: u32 = some.iter().map(|c| c.unknown).sum();
                assert!(unknown * 20 < n + m, "{unknown} of a kind not known");
                println!("| {rule} | {late:.1} ({n}) | {rest:.1} ({m}) |");
                others.push(rest);
            }
            assert!(others[at(Pace::Proven)] < others[at(Pace::Flat)]);
        }
    }
}

/// What a partner sees of a wind-up that goes on growing: by how many ticks its strike is put off once it is on their screen, how far what is drawn of it
/// ever goes back, in hundredths of the whole, and whether it was seen to strike and then to wind up again.
#[test]
fn what_it_looks_like_to_a_partner() {
    let links = [
        (GOOD_WIFI, 0.0),
        (BLUETOOTH, 0.0),
        (BAD_WIFI, 0.0),
        (POOR_BLUETOOTH, 0.0),
        (NET_80, 0.0),
        (NET_150, 0.0),
        (NET_220, 0.0),
        (NET_300, 0.0),
        (GOOD_WIFI, 0.2),
    ];
    for pace in [Pace::Flat, Pace::Proven] {
        println!("\n## {pace:?}");
        head(&[
            "Link",
            "Put off once seen, of 100",
            "By, ticks: median / nine in ten / most",
            "Goes back by more than 1 of 100, of 100",
            "most",
            "Struck too soon, of 100",
        ]);
        for (radio, fade) in &links {
            let jobs: Vec<_> = ATTACKERS
                .iter()
                .flat_map(|who| seeds(FIRST).map(move |seed| (who, seed)))
                .collect();
            let seen = spread_out(&jobs, |(who, seed)| {
                let plan = Plan::new(who, *seed, 0);
                PACE.set(pace);
                let from = plan.tick + 1 + Dice(*seed ^ 0xfade).below(25) as u32 - 12;
                FADE.set((*fade > 0.0).then_some((from, *fade)));
                let still = watched(radio, &plan, None, true);
                FADE.set(None);
                PACE.set(sev_sim::tune::PACE);
                let from = still.shown.unwrap_or(still.looks.len());
                let (mut first, mut last, mut far) = (None, 0.0, 0.0_f32);
                let (mut back, mut struck, mut soon) = (0.0_f32, false, false);
                for look in &still.looks[from..] {
                    match look.attacker.as_ref().map(|p| p.mind) {
                        Some(Mind::WindUp { t, total, .. }) => {
                            first.get_or_insert(total);
                            last = total;
                            back = back.max(far - t / total);
                            far = far.max(t / total);
                            soon |= struck;
                        }
                        Some(Mind::Strike { .. }) => struck = true,
                        _ if struck => break,
                        _ => {}
                    }
                }
                let off = first.map_or(0.0, |f| ((last - f) / DT).round());
                (off as f64, back as f64 * 100.0, soon)
            });
            let put_off = seen.iter().filter(|s| s.0 > 0.0).count();
            let back = seen.iter().map(|s| s.1).fold(0.0, f64::max);
            let often = seen.iter().filter(|s| s.1 > 1.0).count();
            println!(
                "| {}{} | {:.0} | {} | {:.1} | {back:.1} | {:.1} |",
                radio.name,
                if *fade > 0.0 {
                    ", 200 ms without a word"
                } else {
                    ""
                },
                hundredth(put_off, seen.len()),
                cell(spread(seen.iter().map(|s| s.0)), 0),
                hundredth(often, seen.len()),
                hundredth(seen.iter().filter(|s| s.2).count(), seen.len()),
            );
        }
    }
}
