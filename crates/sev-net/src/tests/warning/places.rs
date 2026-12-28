//! Marks 3, 4b, 4c and 5 where they count: every attack that runs down a line or comes down in a circle, at the fair and in the Bathhouse, close to
//! walls, fallen stalls, posts and water, by the rules' own lines and their own longer wind-up.
//!
//! An attack counts if it hurts whoever stands still. Then the same is played once more for every way there is to run, and for a jump, each from
//! 0.35 s after it shows: on the host alone, and for the partner over the network. `SEV_NET_SEEDS=84` makes 504 of them in each of the two places.

use super::*;
use sev_sim::geom::collide_on;
use sev_sim::tune::{LEG_CHARGE_MIN, RAM_FROM};

const TORSO: Parts = Parts(Parts::ALL.0 & !Parts::LEGS.0);

/// Who runs, leaps or slams, and from how near and how far.
const RUNNERS: [Attacker; 6] = [
    Attacker {
        name: "Sprinter's charge",
        kind: ZombieKind::Sprinter,
        parts: Parts::ALL,
        attack: AttackKind::Dash,
        gap: (1.5, 9.0),
        met: false,
    },
    Attacker {
        name: "crooked charge",
        parts: Parts::LEGS,
        attack: AttackKind::LegCharge,
        gap: (LEG_CHARGE_MIN + 0.1, 9.0),
        ..ATTACKERS[0]
    },
    Attacker {
        name: "single leg's hop",
        parts: Parts::LEG_L,
        attack: AttackKind::Hop,
        gap: (0.9, HOP_LENGTH),
        ..ATTACKERS[0]
    },
    Attacker {
        name: "Rammer's run",
        kind: ZombieKind::Rammer,
        parts: Parts::ALL,
        attack: AttackKind::Ram,
        gap: (RAM_FROM, 11.0),
        met: false,
    },
    Attacker {
        name: "run of a Rammer's legs",
        kind: ZombieKind::Rammer,
        parts: Parts::LEGS,
        attack: AttackKind::Ram,
        gap: (LEG_CHARGE_MIN + 0.1, 6.0),
        met: false,
    },
    Attacker {
        name: "Rammer's slam",
        kind: ZombieKind::Rammer,
        parts: TORSO,
        attack: AttackKind::Slam,
        gap: (0.9, 2.0),
        met: false,
    },
];

/// Ticks from the first that shows it to the first in which somebody who has seen it moves.
const SEEN: u32 = 21;
/// So many ways to run, and as many to roll.
const AROUND: usize = 16;

/// This attack somewhere in this place, with some stalls down, if it hurts whoever stands still.
fn somewhere(who: &Attacker, place: Place, dice: &mut Dice) -> Option<(Plan, Log)> {
    let arena = Arena::of(place);
    let mut roll = |a: f32, b: f32| a + (b - a) * dice.unit() as f32;
    let fallen = (0..arena.stalls.len()).fold(0, |m, i| m | ((roll(0.0, 1.0) < 0.5) as u8) << i);
    let ground = Ground {
        fallen,
        place,
        ..Ground::clear(arena)
    };
    let at = Vec2::new(roll(-22.0, 22.0), roll(-15.0, 15.0));
    let from = at - dir(roll(-3.1, 3.1)) * roll(who.gap.0, who.gap.1);
    // Neither stands in anything. Hard by it they may.
    let stands = |p: Vec2, r: f32| {
        is_free(arena, p, r) && collide_on(ground, p, r, true, true).distance(p) < 1e-3
    };
    if !stands(at, SAMURAI_RADIUS) || !stands(from, radius_of(shape_of(who.parts))) {
        return None;
    }
    let plan = Plan {
        seed: dice.next() % 100_000,
        scenario: Scenario::Quiet,
        kind: who.kind,
        parts: who.parts,
        attack: who.attack,
        seat: PARTNER,
        at,
        from,
        out: Vec2::ZERO,
        run: Vec2::ZERO,
        tick: 300 + dice.below(60) as u32,
        pieces: 0,
        place,
        fallen,
        anywhere: true,
    };
    let still = played(&plan, None);
    let begins = still.wound == Some(plan.tick + 1) && !still.other;
    (begins && still.hurt.is_some()).then_some((plan, still))
}

/// Every way out there is.
fn ways_out(plan: &Plan) -> Vec<(Plan, Way)> {
    let round = (0..AROUND).map(|k| dir(k as f32 * std::f32::consts::TAU / AROUND as f32));
    let runs = round.flat_map(|out| [Way::Step, Way::Roll].map(|way| (Plan { out, ..*plan }, way)));
    let all = runs.chain([(*plan, Way::Jump)]);
    all.filter(|(plan, way)| way.is_one(plan)).collect()
}

/// What came of one attack on a partner.
#[derive(Default)]
struct Came {
    /// They get away by one of the ways by which the host would.
    away: bool,
    /// Off the line on the floor, on the host and on their own screen.
    lines: [Option<f32>; 2],
    /// Drawn so far from where the host has it as it strikes and as it hurts.
    struck: f32,
    landed: f32,
    /// How near it came on their own screen each time that it hurt them.
    near: Vec<f32>,
    /// By how many ticks the wind-up was longer, and by how many it should have been.
    longer: (i64, u8),
}

fn came(radio: &Radio, plan: &Plan, alone: &Log, good: &[(Plan, Way)]) -> Came {
    let still = watched(radio, plan, None, true);
    let (log, looks) = (&still.log, &still.looks);
    let wind = |log: &Log| log.struck.unwrap() as i64 - log.wound.unwrap() as i64;
    let mut came = Came {
        lines: [
            log.off_line,
            looks.iter().filter_map(|l| l.off_line).reduce(f32::max),
        ],
        longer: (wind(log) - wind(alone), log.late),
        ..Came::default()
    };
    (came.struck, _) = still.apart(log.struck.unwrap());
    if let Some(hurt) = log.hurt {
        (came.landed, _) = still.apart(hurt);
        came.near.push(still.nearest(false));
    }
    let shown = looks[still.shown.expect("it is seen")].time;
    let start = looks
        .iter()
        .position(|l| l.time >= shown + REACTION - 1e-6)
        .expect("they look on");
    // Off by the first way there is, but a tenth of a second before it is there: whoever is hurt then has to see it.
    let late = log.hurt.unwrap_or(u32::MAX);
    if let Some(n) = looks.iter().position(|l| l.counts.saturating_add(6) > late) {
        let (plan, way) = good[0];
        let run = watched(radio, &plan, Some((still.first + n, way)), true);
        if run.log.hurt.is_some() {
            came.near.push(run.nearest(false));
        }
    }
    for (plan, way) in good {
        let run = watched(radio, plan, Some((still.first + start, *way)), false);
        if run.log.hurt.is_none() {
            came.away = true;
            break;
        }
        // To the end of what they see of it, as word of the hurt is still to come.
        let run = watched(radio, plan, Some((still.first + start, *way)), true);
        came.near.push(run.nearest(false));
    }
    came
}

fn share(all: &[f32], most: f32) -> f64 {
    hundredth(all.iter().filter(|x| **x <= most + 1e-3).count(), all.len())
}

/// The attacks of one place over the links that the marks are for, and over bad Wi-Fi, which is only told.
fn everywhere(place: Place) {
    let mut found = Vec::new();
    let mut none = [0; RUNNERS.len()];
    for (n, who) in RUNNERS.iter().enumerate() {
        let mut dice = Dice(0x51ab ^ (n as u64) << 20 ^ (place.index() as u64) << 40);
        let mut count = 0;
        while count < seeds(1).count() {
            let Some((plan, alone)) = somewhere(who, place, &mut dice) else {
                continue;
            };
            let out = |after: u32| {
                let start = alone.wound.unwrap() + after;
                move |w: &(Plan, Way)| played(&w.0, Some((start, w.1))).hurt.is_none()
            };
            let mut good = ways_out(&plan);
            good.retain(out(SEEN));
            count += 1;
            if good.is_empty() {
                none[n] += 1;
                continue;
            }
            // First those by which there is time left.
            let (early, late): (Vec<_>, Vec<_>) = good.into_iter().partition(out(SEEN + 4));
            found.push((n, plan, alone, [early, late].concat()));
        }
    }
    println!(
        "\n## {place:?}: {} attacks; the host itself has no way out of {none:?} of them",
        found.len() + none.iter().sum::<usize>()
    );
    let mut bad = Vec::new();
    for radio in [GOOD_WIFI, BLUETOOTH, BAD_WIFI] {
        let marked = radio.name != BAD_WIFI.name;
        println!("\n### {place:?}, {}", radio.name);
        head(&[
            "Attack",
            "Of so many with a way out",
            "the partner has none",
            "Off the line, m: host",
            "partner",
            "Apart as it strikes, within 0.15 m, of 100",
            "as it lands",
            "the furthest",
            "Hurts",
            "of them untouched on their own screen",
            "Wind-up longer, ticks",
        ]);
        let (mut struck, mut landed, mut near) = (Vec::new(), Vec::new(), Vec::new());
        for (n, who) in RUNNERS.iter().enumerate() {
            let of = found.iter().filter(|f| f.0 == n);
            let all: Vec<(&Plan, Came)> = of
                .map(|(_, plan, alone, good)| (plan, came(&radio, plan, alone, good)))
                .collect();
            let stuck: Vec<&Plan> = all.iter().filter(|c| !c.1.away).map(|c| c.0).collect();
            let most = |k: usize| all.iter().filter_map(|c| c.1.lines[k]).fold(0.0, f32::max);
            let at = |of: fn(&Came) -> f32| all.iter().map(|c| of(&c.1)).collect::<Vec<f32>>();
            let (began, ended) = (at(|c| c.struck), at(|c| c.landed));
            let hurts: Vec<f32> = all.iter().flat_map(|c| c.1.near.clone()).collect();
            let untouched = hurts.iter().filter(|g| **g > TOUCH + 1e-3).count();
            let odd: Vec<_> = all
                .iter()
                .filter(|c| c.1.longer.0 != c.1.longer.1 as i64)
                .map(|c| (c.1.longer, c.0.seed))
                .collect();
            let longer = spread(all.iter().map(|c| c.1.longer.0 as f64));
            println!(
                "| {} | {} | {} | {:.3} | {:.3} | {:.1} | {:.1} | {:.2} | {} | {untouched} | {} |",
                who.name,
                all.len(),
                stuck.len(),
                most(0),
                most(1),
                share(&began, TOUCH),
                share(&ended, TOUCH),
                began.iter().chain(&ended).copied().fold(0.0, f32::max),
                hurts.len(),
                cell(longer, 0)
            );
            for plan in &stuck {
                println!("no way out: {plan:?}");
            }
            if !odd.is_empty() {
                println!("wind-up longer than told, (longer, told) and seed: {odd:?}");
            }
            if marked {
                if !stuck.is_empty() {
                    bad.push(format!("4b, {}, {}: {}", radio.name, who.name, stuck.len()));
                }
                if most(0) > 0.01 || most(1) > 0.05 {
                    bad.push(format!(
                        "3, {}, {}: {} {}",
                        radio.name,
                        who.name,
                        most(0),
                        most(1)
                    ));
                }
                // By itself, or one that is bad would hide behind the others. A single one says nothing before there have been fifty.
                if untouched * 50 > hurts.len().max(50) {
                    bad.push(format!(
                        "5, {}, {}: {untouched} of {}",
                        radio.name,
                        who.name,
                        hurts.len()
                    ));
                }
                if !odd.is_empty() {
                    bad.push(format!(
                        "wind-up, {}, {}: {}",
                        radio.name,
                        who.name,
                        odd.len()
                    ));
                }
            }
            struck.extend(began);
            landed.extend(ended);
            near.extend(hurts);
        }
        let untouched = near.iter().filter(|g| **g > TOUCH + 1e-3).count();
        println!(
            "\n{place:?}, {}: 4c: {:.1} of 100 within 0.15 m as it strikes, {:.1} as it lands; 5: {untouched} of {} hurts untouched on their own screen",
            radio.name,
            share(&struck, TOUCH),
            share(&landed, TOUCH),
            near.len()
        );
        if marked && (share(&struck, TOUCH) < 95.0 || share(&landed, TOUCH) < 95.0) {
            bad.push(format!("4c, {}", radio.name));
        }
        if marked && untouched * 50 > near.len() {
            bad.push(format!("5, {}: {untouched} of {}", radio.name, near.len()));
        }
    }
    assert!(bad.is_empty(), "{place:?}: {bad:#?}");
}

#[test]
fn there_is_a_way_out_everywhere_at_the_fair() {
    everywhere(Place::Fair);
}

#[test]
fn there_is_a_way_out_everywhere_in_the_bathhouse() {
    everywhere(Place::Bath);
}

/// The last tick after the first of the wind-up in which somebody on the host can still set off and get away, by any way, and all of the ways that are
/// as good. Whoever is safe only now and then, by a bounce, is not: 0.2 s before it has to be safe as well, and all between.
fn last_way_out(plan: &Plan, alone: &Log) -> Option<(u32, Vec<(Plan, Way)>)> {
    let (wound, hurt) = (alone.wound?, alone.hurt?);
    let ways = ways_out(plan);
    (SEEN..=hurt - wound).rev().find_map(|after| {
        let safe = |w: &&(Plan, Way)| {
            (after.saturating_sub(12)..=after)
                .rev()
                .all(|k| played(&w.0, Some((wound + k, w.1))).hurt.is_none())
        };
        let good: Vec<_> = ways.iter().filter(safe).copied().collect();
        (!good.is_empty()).then_some((after, good))
    })
}

/// Mark 4 in real places, and of all that is seen of an attack. The partner sets off as late as the host could at the latest, less what the link may
/// cost them (0.10 s, over bad Wi-Fi 0.20 s), from the moment at which the attacker winds up *and* its line or circle is on the floor. This is what
/// notices a warning that comes late: the runners take their time, and 0.35 s after it shows there is a way out for long.
fn as_long_as_the_host(place: Place) {
    let mut found = Vec::new();
    for (n, who) in RUNNERS.iter().enumerate() {
        let mut dice = Dice(0x51ab ^ (n as u64) << 20 ^ (place.index() as u64) << 40);
        let mut count = 0;
        while count < seeds(1).count() {
            if let Some((plan, alone)) = somewhere(who, place, &mut dice) {
                count += 1;
                if let Some((after, good)) = last_way_out(&plan, &alone) {
                    found.push((n, plan, after, good));
                }
            }
        }
    }
    println!(
        "\n## {place:?}: in {} of {} the host itself has no such way out",
        RUNNERS.len() * seeds(1).count() - found.len(),
        RUNNERS.len() * seeds(1).count()
    );
    let mut bad = Vec::new();
    for (radio, less) in [(GOOD_WIFI, 0.1), (BLUETOOTH, 0.1), (BAD_WIFI, 0.2)] {
        println!(
            "\n### {place:?}, {}: {less} s less than the host",
            radio.name
        );
        head(&[
            "Attack",
            "Of",
            "Host, s",
            "too late",
            "never all shown",
            "Shown after the wind-up began, s",
            "line after the attacker, s",
        ]);
        for (n, who) in RUNNERS.iter().enumerate() {
            let (mut all, mut late, mut unseen) = (0, 0, 0);
            let (mut hosts, mut shown, mut between) = (Vec::new(), Vec::new(), Vec::new());
            for (_, plan, after, good) in found.iter().filter(|f| f.0 == n) {
                all += 1;
                let host = (*after as f32 * DT) as f64;
                hosts.push(host);
                let still = watched(&radio, plan, None, true);
                let looks = &still.looks;
                let winds = still.shown.expect("it is seen");
                let marked = looks.iter().position(|l| l.marked && !l.strikes());
                let Some(marked) = marked else {
                    unseen += 1;
                    continue;
                };
                let from = looks[winds.max(marked)].time;
                shown.push(from - still.wound_at);
                between.push(looks[marked].time - looks[winds].time);
                // The last frame by then.
                let start = looks.iter().rposition(|l| l.time <= from + host - less);
                let start = still.first + start.unwrap();
                let away = |w: &(Plan, Way)| {
                    let run = watched(&radio, &w.0, Some((start, w.1)), false);
                    run.log.hurt.is_none()
                };
                if !good.iter().any(away) {
                    late += 1;
                    println!("too late: {plan:?}");
                }
            }
            let cell = |of: Vec<f64>| match of.is_empty() {
                true => "-".into(),
                false => cell(spread(of.into_iter()), 3),
            };
            println!(
                "| {} | {all} | {} | {late} | {unseen} | {} | {} |",
                who.name,
                cell(hosts),
                cell(shown),
                cell(between)
            );
            if late + unseen > 0 {
                bad.push(format!(
                    "{}, {}: {late} too late and {unseen} never shown, of {all}",
                    radio.name, who.name
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{place:?}: {bad:#?}");
}

#[test]
fn a_partner_can_wait_nearly_as_long_as_the_host_at_the_fair() {
    as_long_as_the_host(Place::Fair);
}

#[test]
fn a_partner_can_wait_nearly_as_long_as_the_host_in_the_bathhouse() {
    as_long_as_the_host(Place::Bath);
}
