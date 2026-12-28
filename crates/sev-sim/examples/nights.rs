//! Whole nights played by scripted players, for balancing: how many are lasted, and whether anybody ever has to wait for company.
//! `cargo run --release -p sev-sim --example nights -- fair 2 300 [first seed]`; place, players, nights. Never more than four threads.
//! `… -- all 0 300 [first seed]` plays the fair and the Bathhouse with one to four. Two builds with the same digest played the same nights.

use sev_sim::bot::Bot;
use sev_sim::cut::{radius_of, shape_of};
use sev_sim::tune::*;
use sev_sim::*;
use std::collections::{BTreeMap, BTreeSet};

/// Anything this near a standing samurai is in sight of them and may attack.
const REACH: f32 = 10.0;

#[derive(Default, Clone)]
struct Night {
    seed: u64,
    secs: f32,
    lasted: bool,
    /// From act 1 on. The longest without an arrival, twenty on their feet or not; the same while there is room for one more on its feet;
    /// the longest with nobody on their feet; the longest with nothing near anybody that could attack.
    dry: f32,
    wait: f32,
    bare: f32,
    calm: f32,
    pieces: usize,
    wholes: usize,
    joins: usize,
    /// Processions in act 1 and act 2, and the longest from one to the next.
    rows: [usize; 2],
    apart: f32,
    /// Arrivals in the last stretch and in the busiest one as long before it.
    rush: usize,
    before: usize,
    /// Mean pieces, mean wholes and arrivals in each act and in the last stretch.
    mean: [f32; 4],
    mean_up: [f32; 4],
    came: [usize; 4],
    /// Zombies there are as the last stretch begins and at the end, and when the longest wait was over.
    zombies: [usize; 2],
    waited_till: f32,
    /// Blows taken in each act and in the last stretch, and from what: the five kinds whole, then loose uppers, legs and the rest.
    blows: [usize; 4],
    from: [usize; 8],
    /// Of the joins, those a hugger did; and of the others, how many with a standing samurai within `REUNITE_SCARE` of either, and how many
    /// with one that was struck less than `UNHIT_FOR` ago. And how near the nearest samurai ever was.
    hugged: usize,
    beside: usize,
    bruised: usize,
    nearest: f32,
    /// Blows that cost balance and left somebody standing, and after how many of them the same samurai was struck again within `AGAIN`.
    hurt: usize,
    again: usize,
    /// How long each who fell was down, unless the night ended with it; and how many of them were never pulled up.
    down: Vec<f32>,
    left_down: usize,
    /// What there may never be: parts lost or there twice, and blows by a charge that did not touch.
    broken: usize,
    untouched: usize,
    /// Blades that went into a whole zombie and only batted it away, as there were as many pieces as there may be.
    uncut: usize,
    /// The longest anybody stayed on the same spot with nothing to do and nobody near.
    rooted: f32,
    /// Everything there was to see, once a second.
    digest: u64,
}

/// Struck again within this many seconds.
const AGAIN: f32 = 3.0;

/// A piece as it was a tick ago, when a blow last landed on it, and since when it has been where it is.
struct Was {
    p: Piece,
    hit_at: Option<u32>,
    spot: (glam::Vec2, u32),
}

/// FNV-1a over what the world says of itself: that tells every float apart.
fn digest(so_far: u64, w: &World) -> u64 {
    format!("{w:?}").bytes().fold(so_far, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Follows every piece through a night, for the figures that take more than one tick to tell.
#[derive(Default)]
struct Watch {
    was: BTreeMap<PieceId, Was>,
    /// For each samurai: when they were last hurt and have not been struck since, and when they fell.
    hurt_at: [Option<u32>; MAX_PLAYERS],
    fell_at: [Option<u32>; MAX_PLAYERS],
}

impl Watch {
    /// After a tick. `up` says who was standing and here before it: that is what the joining went by.
    fn look(&mut self, s: &Sim, up: &[bool], n: &mut Night) {
        let (w, tick) = (s.world(), s.world().tick);
        let arena = arena::Arena::of(w.place);
        let near = |at: glam::Vec2| {
            let standing = w.players.iter().zip(up).filter(|p| *p.1);
            standing.map(|p| p.0.pos.distance(at)).fold(f32::MAX, f32::min)
        };
        // Blows come before joins.
        for e in s.events() {
            match *e {
                Event::Cut { kept, loose, .. } => {
                    for id in [kept, loose] {
                        if let Some(o) = self.was.get_mut(&id) {
                            o.hit_at = Some(tick);
                        }
                    }
                }
                Event::Bat { piece, .. } => {
                    n.uncut += w.pieces.iter().any(|p| p.id == piece && p.shape == Shape::Whole) as usize;
                    if let Some(o) = self.was.get_mut(&piece) {
                        o.hit_at = Some(tick);
                    }
                }
                Event::StallDown { stall } => {
                    let spot = &arena.stalls[stall as usize];
                    for o in self.was.values_mut() {
                        let big = matches!(o.p.shape, Shape::Whole | Shape::Upper | Shape::Legs);
                        if o.p.pos.distance(o.p.pos.clamp(spot.min, spot.max)) <= if big { radius_of(o.p.shape) } else { 0.0 } {
                            o.hit_at = Some(tick);
                        }
                    }
                }
                _ => {}
            }
        }
        let here: BTreeSet<PieceId> = w.pieces.iter().map(|p| p.id).collect();
        for e in s.events() {
            let Event::Joined { piece } = *e else { continue };
            let Some(b) = w.pieces.iter().find(|p| p.id == piece) else { continue };
            let Some(body) = self.was.get(&piece) else {
                // Cut off and on again in one tick.
                n.bruised += 1;
                continue;
            };
            let went_on = self.was.values().filter(|o| !here.contains(&o.p.id) && o.p.kind == b.kind && b.parts.has(o.p.parts));
            let part = went_on.min_by(|x, y| x.p.pos.distance(b.pos).total_cmp(&y.p.pos.distance(b.pos)));
            let held = |o: &Was| matches!(o.p.mind, Mind::Held { .. });
            if held(body) || part.is_some_and(held) {
                n.hugged += 1;
                continue;
            }
            let both = [Some(body), part];
            let dist = both.iter().flatten().map(|o| near(o.p.pos)).fold(f32::MAX, f32::min);
            n.nearest = n.nearest.min(dist);
            n.beside += (dist < REUNITE_SCARE) as usize;
            let fresh = |o: &&Was| o.hit_at.is_some_and(|t| ((tick - t) as f32) < UNHIT_FOR * TICK_HZ as f32);
            n.bruised += both.iter().flatten().any(fresh) as usize;
        }
        let again = (AGAIN * TICK_HZ as f32) as u32;
        for e in s.events() {
            match *e {
                Event::Hurt { player, .. } | Event::Tripped { player, .. } => {
                    let k = player as usize;
                    n.again += self.hurt_at[k].take().is_some_and(|t| tick - t <= again) as usize;
                    if matches!(*e, Event::Hurt { balance: 1.., .. }) {
                        n.hurt += 1;
                        self.hurt_at[k] = Some(tick);
                    }
                    let by = w.pieces.iter().find(|p| p.id == piece_of(e)).unwrap();
                    if let Mind::Strike { attack, .. } = by.mind {
                        let d = w.players[k].pos - by.pos;
                        let touch = radius_of(by.shape) + SAMURAI_RADIUS + 1e-3;
                        n.untouched += (is_charge(attack) && (d.length() > touch || d.dot(geom::dir(by.aim)) < -HIT_PAD - 1e-3)) as usize;
                    }
                }
                Event::Down { player } => self.fell_at[player as usize] = Some(tick),
                Event::Rescued { fallen, .. } => {
                    if let Some(t) = self.fell_at[fallen as usize].take() {
                        n.down.push((tick - t) as f32 * DT);
                    }
                }
                _ => {}
            }
        }
        let mut parts: BTreeMap<PieceId, u16> = BTreeMap::new();
        for p in &w.pieces {
            let all = parts.entry(p.origin).or_default();
            n.broken += (*all & p.parts.0 != 0 || p.shape != shape_of(p.parts)) as usize;
            *all |= p.parts.0;
        }
        n.broken += parts.values().filter(|p| **p != Parts::ALL.0).count();
        let mut now = BTreeMap::new();
        for p in &w.pieces {
            let old = self.was.remove(&p.id);
            let fresh = s.events().iter().any(|e| matches!(*e, Event::Cut { loose, .. } if loose == p.id)).then_some(tick);
            let mut o = old.unwrap_or(Was { p: p.clone(), hit_at: fresh, spot: (p.pos, tick) });
            let beside = w.players.iter().any(|s| s.pos.distance(p.pos) < 5.0);
            if p.pos.distance(o.spot.0) > 0.5 || p.mind != Mind::Roam || beside {
                o.spot = (p.pos, tick);
            }
            n.rooted = n.rooted.max((tick - o.spot.1) as f32 * DT);
            o.p = p.clone();
            now.insert(p.id, o);
        }
        self.was = now;
        if tick.is_multiple_of(TICK_HZ) || w.over.is_some() {
            n.digest = digest(n.digest, w);
        }
        if w.over.is_some() {
            for t in self.fell_at.iter().flatten().filter(|t| **t < tick) {
                n.down.push((tick - t) as f32 * DT);
                n.left_down += 1;
            }
        }
    }
}

fn piece_of(e: &Event) -> PieceId {
    match *e {
        Event::Hurt { piece, .. } | Event::Tripped { piece, .. } => piece,
        _ => 0,
    }
}

fn night(place: Place, players: u8, seed: u64) -> Night {
    let mut s = Sim::new(RunConfig { seed, players, scenario: Scenario::Night, place, ..RunConfig::default() });
    let mut bots: Vec<Bot> = (0..players as usize).map(|k| Bot::new(k, seed * 2 + k as u64, 20)).collect();
    let mut n = Night { seed, nearest: f32::MAX, digest: 0xcbf2_9ce4_8422_2325, ..Night::default() };
    let mut watch = Watch::default();
    let (mut full, mut last_whole, mut last_near) = (0.0f32, 0.0f32, 0.0f32);
    let mut came: Vec<f32> = Vec::new();
    let mut many = [0u32; 4];
    let zombies = |w: &World| {
        let mut all: Vec<PieceId> = w.pieces.iter().map(|p| p.origin).collect();
        all.sort_unstable();
        all.dedup();
        all.len()
    };
    while s.world().over.is_none() {
        let inputs: Vec<PlayerInput> = bots.iter_mut().map(|b| b.input(s.world())).collect();
        let standing = |s: &Samurai| s.connected && !matches!(s.stance, Stance::Down { .. });
        let before: Vec<bool> = s.world().players.iter().map(standing).collect();
        s.step(&inputs);
        watch.look(&s, &before, &mut n);
        let (w, now) = (s.world(), s.world().score.ticks as f32 * DT);
        for e in s.events() {
            match e {
                Event::Arrive { .. } => came.push(now),
                Event::Joined { .. } => n.joins += 1,
                Event::Hurt { piece, .. } => {
                    n.blows[if now >= NIGHT_LENGTH - NIGHT_RUSH { 3 } else { act_at(w.score.ticks) as usize }] += 1;
                    if let Some(p) = w.pieces.iter().find(|p| p.id == *piece) {
                        let from = match p.shape {
                            Shape::Whole => p.kind as usize,
                            Shape::Upper => 5,
                            Shape::Legs => 6,
                            _ => 7,
                        };
                        n.from[from] += 1;
                    }
                }
                _ => {}
            }
        }
        let up = w.pieces.iter().filter(|p| p.shape == Shape::Whole).count();
        if up > 0 {
            last_whole = now;
        }
        if up >= sev_sim::tune::many(players as usize).wholes {
            full = now;
        }
        let able = |p: &&Piece| !matches!(p.mind, Mind::Arrive { .. } | Mind::Held { .. } | Mind::Away { .. });
        let up_and_here = |s: &&Samurai| s.connected && !matches!(s.stance, Stance::Down { .. });
        if w.players.iter().filter(up_and_here).any(|s| w.pieces.iter().filter(able).any(|p| p.pos.distance(s.pos) < REACH)) {
            last_near = now;
        }
        if now >= ACTS[1] {
            let last = came.last().copied().unwrap_or(0.0);
            n.dry = n.dry.max(now - last);
            if now - last.max(full) > n.wait {
                (n.wait, n.waited_till) = (now - last.max(full), now);
            }
            n.bare = n.bare.max(now - last_whole);
            n.calm = n.calm.max(now - last_near);
        }
        n.pieces = n.pieces.max(w.pieces.len());
        n.wholes = n.wholes.max(up);
        let part = if now >= NIGHT_LENGTH - NIGHT_RUSH { 3 } else { act_at(w.score.ticks) as usize };
        many[part] += 1;
        n.came[part] += s.events().iter().filter(|e| matches!(e, Event::Arrive { .. })).count();
        if n.zombies[0] == 0 && part == 3 {
            n.zombies[0] = zombies(w);
        }
        n.mean[part] += w.pieces.len() as f32;
        n.mean_up[part] += up as f32;
    }
    for ((pieces, up), many) in n.mean.iter_mut().zip(&mut n.mean_up).zip(many) {
        *pieces /= many.max(1) as f32;
        *up /= many.max(1) as f32;
    }
    n.zombies[1] = zombies(s.world());
    n.secs = s.world().score.ticks as f32 * DT;
    n.lasted = s.world().over == Some(End::Bell);
    let mut rows: Vec<f32> = Vec::new();
    for (i, t) in came.iter().enumerate() {
        let row = came.get(i + 2).is_some_and(|third| third - t < 2.0 * PARADE_STEP + 0.1);
        if row && rows.last().is_none_or(|l| t - l > PARADE_SIZE.1 as f32 * PARADE_STEP) {
            rows.push(*t);
        }
    }
    n.rows = [1, 2].map(|a| rows.iter().filter(|t| act_at((**t * TICK_HZ as f32) as u32) == a).count());
    n.apart = rows.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
    let within = |from: f32| came.iter().filter(|t| (from..from + NIGHT_RUSH).contains(t)).count();
    let last = NIGHT_LENGTH - NIGHT_RUSH;
    n.rush = within(last);
    n.before = came.iter().filter(|t| **t + NIGHT_RUSH <= last).map(|t| within(*t)).max().unwrap_or(0);
    n
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (players, many, first) = (number(1, 2) as u8, number(2, 300), number(3, 0));
    let place = match args.first().map(String::as_str) {
        Some("all") => {
            for (place, players) in [Place::Fair, Place::Bath].into_iter().flat_map(|p| (1..=4).map(move |n| (p, n))) {
                tell(place, players, many, first);
            }
            return;
        }
        Some("bath") => Place::Bath,
        Some("train") => Place::Train,
        Some("snow") => Place::Snow,
        _ => Place::Fair,
    };
    tell(place, players, many, first);
}

fn tell(place: Place, players: u8, many: u64, first: u64) {
    let next = std::sync::atomic::AtomicU64::new(0);
    let mut runs: Vec<Night> = std::thread::scope(|scope| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= many {
                    return done;
                }
                done.push(night(place, players, first + i));
            }
        };
        let hands: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    runs.sort_by_key(|r| r.seed);
    let lasted: Vec<&Night> = runs.iter().filter(|r| r.lasted).collect();
    let share = lasted.len() as f32 / runs.len() as f32;
    let give = (share * (1.0 - share) / runs.len() as f32).sqrt() * 196.0;
    let mut secs: Vec<f32> = runs.iter().map(|r| r.secs).collect();
    secs.sort_by(f32::total_cmp);
    let worst = |f: fn(&Night) -> f32| {
        let r = runs.iter().max_by(|a, b| f(a).total_cmp(&f(b))).unwrap();
        format!("{:.1} (seed {})", f(r), r.seed)
    };
    let mean = |f: &dyn Fn(&Night) -> f32| runs.iter().map(f).sum::<f32>() / runs.len() as f32;
    println!(
        "{place:?} {players}: lasted {} of {} = {:.1}% +-{give:.0}; seconds least {:.0} quarter {:.0} half {:.0}",
        lasted.len(),
        runs.len(),
        share * 100.0,
        secs[0],
        secs[secs.len() / 4],
        secs[secs.len() / 2]
    );
    println!(
        "  wait {} up to {:.0} s  dry {}  bare {}  calm {}  pieces {}  wholes {}",
        worst(|r| r.wait),
        runs.iter().max_by(|a, b| a.wait.total_cmp(&b.wait)).unwrap().waited_till,
        worst(|r| r.dry),
        worst(|r| r.bare),
        worst(|r| r.calm),
        worst(|r| r.pieces as f32),
        worst(|r| r.wholes as f32)
    );
    // The rules bring somebody after this at the latest, if there is room.
    let late = NIGHT_QUIET * if players == 1 { ALONE_GAP } else { 1.0 } + 0.1;
    let count = |f: fn(&Night) -> bool| runs.iter().filter(|r| f(r)).count();
    println!(
        "  nights with wait > {late:.1}: {}, > 15: {}, dry > 20: {}, bare > 5: {}, calm > 5: {}, 96 pieces: {}; joins {:.0} a night",
        runs.iter().filter(|r| r.wait > late).count(),
        count(|r| r.wait > 15.0),
        count(|r| r.dry > 20.0),
        count(|r| r.bare > 5.0),
        count(|r| r.calm > 5.0),
        count(|r| r.pieces >= 96),
        mean(&|r| r.joins as f32)
    );
    let of = |f: &dyn Fn(&Night) -> usize| {
        let v: Vec<usize> = lasted.iter().map(|r| f(r)).collect();
        format!(
            "{}..{} mean {:.1}",
            v.iter().min().unwrap_or(&0),
            v.iter().max().unwrap_or(&0),
            v.iter().sum::<usize>() as f32 / v.len().max(1) as f32
        )
    };
    println!(
        "  lasted ones: rows act 1 {}, act 2 {}, furthest apart {:.0} s; rush {} against {}, no rush in {}",
        of(&|r| r.rows[0]),
        of(&|r| r.rows[1]),
        lasted.iter().map(|r| r.apart).fold(0.0, f32::max),
        of(&|r| r.rush),
        of(&|r| r.before),
        lasted.iter().filter(|r| r.rush <= r.before).count()
    );
    let short = |f: fn(&Night) -> bool| lasted.iter().filter(|r| f(r)).map(|r| r.seed).take(8).collect::<Vec<_>>();
    println!(
        "    such as: no rush {:?}, fewer than four rows in an act {:?}, more than 33 s apart {:?}",
        short(|r| r.rush <= r.before),
        short(|r| r.rows[0].min(r.rows[1]) < 4),
        short(|r| r.apart > 33.0)
    );
    let kept_out: Vec<(u64, f32, f32)> = runs.iter().filter(|r| r.wait > late).map(|r| (r.seed, r.wait, r.waited_till)).collect();
    println!("    kept out for longer than the rules mean to (seed, seconds, until): {kept_out:.1?}");
    let uncut: Vec<(u64, usize)> = runs.iter().filter(|r| r.uncut > 0).map(|r| (r.seed, r.uncut)).collect();
    println!("    whole ones struck and not cut (seed, blows): {uncut:?}");
    let by = |f: &dyn Fn(&Night) -> [f32; 4]| {
        [0, 1, 2, 3].map(|k| {
            let v: Vec<f32> = runs.iter().map(|r| f(r)[k]).filter(|m| *m > 0.0).collect();
            v.iter().sum::<f32>() / v.len().max(1) as f32
        })
    };
    println!("  by act and in the rush: pieces {:.1?}, on their feet {:.1?}", by(&|r| r.mean), by(&|r| r.mean_up));
    println!(
        "  blows a night by act and in the rush {:.1?}, from whole shufflers, sprinters, boxers, huggers, drummers {:.1?}, uppers, legs, the rest {:.1?}",
        [0, 1, 2, 3].map(|k| mean(&|r| r.blows[k] as f32)),
        [0, 1, 2, 3, 4].map(|k| mean(&|r| r.from[k] as f32)),
        [5, 6, 7].map(|k| mean(&|r| r.from[k] as f32))
    );
    println!(
        "  lasted ones: arrivals {}, {}, {}, {}; zombies as the rush begins {}, at the end {}",
        of(&|r| r.came[0]),
        of(&|r| r.came[1]),
        of(&|r| r.came[2]),
        of(&|r| r.came[3]),
        of(&|r| r.zombies[0]),
        of(&|r| r.zombies[1])
    );
    let sum = |f: &dyn Fn(&Night) -> usize| runs.iter().map(f).sum::<usize>();
    println!(
        "  joins in all {} = {:.1} a night, a hugger's {}; by themselves with somebody within {REUNITE_SCARE} m {}, struck less than {UNHIT_FOR} s ago {}; nearest {:.2} m",
        sum(&|r| r.joins),
        mean(&|r| r.joins as f32),
        sum(&|r| r.hugged),
        sum(&|r| r.beside),
        sum(&|r| r.bruised),
        runs.iter().map(|r| r.nearest).fold(f32::MAX, f32::min)
    );
    let (hurt, again) = (sum(&|r| r.hurt), sum(&|r| r.again));
    let share = again as f32 / hurt.max(1) as f32;
    let give = (share * (1.0 - share) / hurt.max(1) as f32).sqrt() * 196.0;
    let mut down: Vec<f32> = runs.iter().flat_map(|r| r.down.iter().copied()).collect();
    down.sort_by(f32::total_cmp);
    println!("  struck again within {AGAIN} s of losing balance {again} of {hurt} = {:.1}% +-{give:.1}", share * 100.0);
    if down.is_empty() {
        println!("  down: never, or the night ended with it, as it does alone");
    } else {
        println!(
            "  down {} times, mean {:.2} s, nine in ten under {:.1}, longest {:.1}, never pulled up {}",
            down.len(),
            down.iter().sum::<f32>() / down.len() as f32,
            down[down.len() * 9 / 10],
            down[down.len() - 1],
            sum(&|r| r.left_down)
        );
    }
    println!(
        "  whole ones struck and not cut {} in {} nights; parts lost or doubled {}, hit without a touch {}, longest on one spot {}; digest {:016x}",
        sum(&|r| r.uncut),
        runs.iter().filter(|r| r.uncut > 0).count(),
        sum(&|r| r.broken),
        sum(&|r| r.untouched),
        worst(|r| r.rooted),
        runs.iter().fold(0u64, |h, r| h.rotate_left(5) ^ r.digest)
    );
}
