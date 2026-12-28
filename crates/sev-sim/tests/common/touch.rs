//! Whether whoever is hurt has been touched, as anybody sees it on their screen: by the body and its arm where they are drawn in the tick of the hurt.
//! Nothing here asks where the rules have a blow begin, but for [`Hit::began`], which is there to be set beside the rest.
//!
//! The tests of the net and `examples/count.rs` count with this as well.
#![allow(dead_code)]

use glam::Vec2;
use sev_sim::cut::radius_of;
use sev_sim::geom::dir;
use sev_sim::mind::footprint_hits;
use sev_sim::tune::{HIT_PAD, SAMURAI_RADIUS, SLAM_RADIUS};
use sev_sim::*;
use std::collections::BTreeMap;

/// Somebody who is hurt has to have had so many ticks to see that it would come from there: 0.3 s.
pub const WARNED: u32 = 18;
/// So many ticks after a roll has stopped protecting are told apart.
pub const AFTER_A_ROLL: u32 = 10;
/// Whoever is moved less than this has not been moved, in metres.
const MOVED: f32 = 0.05;

/// Where the blow of a body that is drawn here is struck from: its own place, but for how far its own lunge has taken it.
pub fn drawn_from(p: &Piece) -> Vec2 {
    match p.mind {
        Mind::Strike { t, .. } if !is_charge(p_attack(p)) => p.pos - p.vel * t,
        _ => p.pos,
    }
}

fn p_attack(p: &Piece) -> AttackKind {
    match p.mind {
        Mind::Strike { attack, .. } | Mind::WindUp { attack, .. } => attack,
        _ => AttackKind::Swat,
    }
}

/// Whether this strike, struck from `from`, touches a samurai at `me`.
pub fn touches(p: &Piece, w: &World, from: Vec2, me: Vec2) -> bool {
    let Mind::Strike { attack, t, total } = p.mind else {
        return false;
    };
    let d = me - p.pos;
    let way = dir(if matches!(attack, AttackKind::LegCharge | AttackKind::Hop) { p.yaw } else { p.aim });
    let wide = ram_of(p, w.ground()).map_or(radius_of(p.shape) + SAMURAI_RADIUS, |r| r.half_width);
    let bodies = d.length() <= wide + 1e-3 && d.dot(way) >= -HIT_PAD - 1e-3;
    if is_charge(attack) || attack == AttackKind::Headbutt && p.shape == Shape::Whole {
        return bodies;
    }
    if attack == AttackKind::Slam {
        return me.distance(from) <= SLAM_RADIUS + 1e-3;
    }
    let shape = attack_shape(attack, p.kind).1;
    // A fist is no further along than its blow is, unless the body itself is there.
    let reached = match shape {
        Footprint::Lane { length, .. } if !bodies => length * ((t + DT * 3.0) / total).min(1.0) + HIT_PAD,
        _ => f32::MAX,
    };
    let ahead = !matches!(shape, Footprint::Lane { .. }) || d.dot(way) >= -HIT_PAD - 1e-3;
    // The last digit of a sum is nobody's fault.
    ahead
        && (0..9).any(|k| {
            footprint_hits(
                shape,
                from,
                p.aim,
                me + if k == 0 { Vec2::ZERO } else { dir(k as f32 * std::f32::consts::FRAC_PI_4) * 2e-3 },
                reached,
            )
        })
}

/// By how many metres it misses.
pub fn misses_by(p: &Piece, w: &World, from: Vec2, me: Vec2) -> f32 {
    let near = |r: &f32| (0..32).any(|k| touches(p, w, from, me + dir(k as f32 * 0.19635) * *r));
    (0..100).map(|i| i as f32 * 0.03).find(near).unwrap_or(3.0)
}

/// Who has pushed or shouldered aside whoever strikes, since they announced it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[allow(clippy::enum_variant_names)]
pub enum Pushed {
    ByNobody,
    ByWhomItHurts,
    ByAPartner,
}

/// Somebody has been hurt.
#[derive(Clone, Debug)]
pub struct Hit {
    pub tick: u32,
    pub player: u8,
    pub piece: PieceId,
    pub kind: ZombieKind,
    pub attack: AttackKind,
    /// They were touched where the body and its arm are drawn; if not, by how much it misses, in metres.
    pub touched: bool,
    pub misses: f32,
    /// The same, asked from where the blow began: so it was counted until 27 December 2026.
    pub began: bool,
    /// The same blow would have got them from where the body stood 0.3 s before, or from where it announced the blow: they could see that it would come here.
    pub warned: bool,
    pub pushed: Pushed,
    /// For so many ticks on end up to the hurt the blow, struck from where the body stood in each, would have got them: where they are in the end, and where
    /// they were in each.
    pub seen: [u32; 2],
    /// Ticks since it announced the blow.
    pub wound: u32,
    /// How far something else than its own feet has moved it since it announced the blow, and how far of that as it struck.
    pub moved: f32,
    pub moved_striking: f32,
    /// Ticks since bodies had last pushed whoever is hurt by more than half a metre within 0.3 s. The tick of the hurt itself does not count.
    pub since_pressed: Option<u32>,
    /// Ticks since whoever is hurt was last protected by a roll.
    pub since_roll: Option<u32>,
    /// That roll met whoever strikes while it stood firm: in the last 0.15 s of its wind-up, or (true) striking.
    pub met_firm: Option<bool>,
}

impl Hit {
    /// Just after a roll, and by somebody who has been moved.
    pub fn is_after_a_roll(&self) -> bool {
        self.moved > MOVED && self.since_roll.is_some_and(|t| t <= AFTER_A_ROLL)
    }
}

#[derive(Default)]
struct Track {
    /// Where it was, tick by tick.
    was: Vec<(u32, Vec2)>,
    /// Where it announced the blow.
    place: Vec2,
    since: u32,
    attacks: bool,
    pushed: Option<u8>,
    moved: f32,
    striking: f32,
    seen: u32,
    /// When a roll of each samurai last met it standing firm, and whether it was striking.
    met: [Option<(u32, bool)>; MAX_PLAYERS],
    /// Which of `attacks` it is about, and since when it has been back.
    now: Option<usize>,
    back: Option<u32>,
    attack: Option<AttackKind>,
    hurt: Vec<(Pushed, f32)>,
}

/// A blow whose striker was pushed or shouldered aside while it struck.
#[derive(Clone, Debug)]
pub struct Blow {
    pub attack: AttackKind,
    pub far: f32,
    /// Whom it hurt, and how far it had been moved by then.
    pub hurt: Vec<(Pushed, f32)>,
}

/// How often blows were struck by somebody who was moved further than so far while striking, and whom they hurt.
pub fn moved_blows(blows: &[Blow], games: usize) -> String {
    let mut all = format!("{} blows by somebody moved while striking, in {games} games", blows.len());
    for far in [0.1, 0.2, 0.35, 0.5, 0.7] {
        let those: Vec<_> = blows.iter().filter(|b| b.far > far).collect();
        let hurt = |who: Pushed| those.iter().flat_map(|b| &b.hurt).filter(|h| h.0 == who).count();
        let lost = those.iter().flat_map(|b| &b.hurt).filter(|h| h.1 > far).count();
        all += &format!(
            "; over {far:.2} m {} ({:.2} a game), they hurt who pushed {}, a partner {}, another {}; of those hurts {lost} when it had already been moved so far",
            those.len(), those.len() as f32 / games.max(1) as f32, hurt(Pushed::ByWhomItHurts), hurt(Pushed::ByAPartner), hurt(Pushed::ByNobody)
        );
    }
    all
}

/// Nearer than this to where it announced its blow, whoever was shouldered aside is back, in metres.
const BACK: f32 = 0.05;
/// How far somebody has to be shouldered for the two rules that are compared, and what else is asked.
pub const FAR: [f32; 5] = [BACK, 0.25, 0.30, 0.35, 0.40];

/// Whom an attack hurt: when, for how long it could be seen that it would come there, and how long its striker had been back in its place.
#[derive(Clone, Copy, Debug)]
pub struct Harm {
    pub tick: u32,
    pub player: u8,
    pub seen: u32,
    pub back: u32,
}

/// An attack, from when it is announced to its end.
#[derive(Clone, Debug)]
pub struct Attack {
    pub piece: PieceId,
    /// Neither a run nor a slam, and nothing of a Rammer's.
    pub stands: bool,
    pub since: u32,
    pub struck: Option<u32>,
    /// The largest distance from where it was announced, but for its own lunge: every tick in which that grew, by which samurai, and whether they rolled.
    pub off: Vec<(u32, f32, u8, bool)>,
    /// For how long it had been back in its place as it struck.
    pub back: u32,
    /// Where it struck from, and every tick in which it was pushed further from there than before, but for its lunge.
    pub from: Vec2,
    pub shoved: Vec<(u32, f32)>,
    pub hurt: Vec<Harm>,
}

impl Attack {
    /// When it was first further off than that.
    fn out(&self, far: f32) -> Option<(u32, f32, u8, bool)> {
        self.off.iter().find(|o| o.1 > far).copied()
    }
    /// When it was first pushed further than that while it struck.
    fn shoved(&self, far: f32) -> Option<u32> {
        self.shoved.iter().find(|o| o.1 > far).map(|o| o.0)
    }
    /// The hurts that nobody could see coming for 0.3 s.
    fn unseen(&self) -> impl Iterator<Item = &Harm> {
        self.hurt.iter().filter(|h| self.stands && h.seen < WARNED)
    }
}

/// What two rules would do to the standing attacks of these games, by what happened in them without either. R1: whoever is shouldered further aside than that,
/// from the announcement to the end of the blow, loses what is still to come of the attack. R2: they strike no sooner than 0.3 s after they are back, and lose
/// it only if it happens while they strike. A hurt that has been stays in both.
pub fn two_rules(games: &[(String, Vec<Attack>)]) -> String {
    let all = || games.iter().flat_map(|g| g.1.iter().map(move |a| (&g.0, a))).filter(|a| a.1.stands);
    let n = games.len().max(1) as f32;
    let begun = all().count();
    let part = |k: usize| format!("{k} ({:.2} a game, {:.1} of 100)", k as f32 / n, 100.0 * k as f32 / begun.max(1) as f32);
    let others = games.iter().map(|g| g.1.iter().filter(|a| !a.stands).count()).sum::<usize>();
    let mut say = format!(
        "{begun} standing attacks announced in {} games ({:.1} a game), and {others} runs, slams and Rammers' that are left out",
        games.len(),
        begun as f32 / n
    );
    for far in FAR {
        let gone = || all().filter_map(move |(g, a)| Some((g, a, a.out(far)?)));
        let had = gone().filter(|(_, a, o)| a.hurt.iter().any(|h| h.tick < o.0)).count();
        let r2_lost = all().filter(|(_, a)| a.shoved(far).is_some()).count();
        let had_struck = all().filter(|(_, a)| a.shoved(far).is_some_and(|o| a.hurt.iter().any(|h| h.tick < o))).count();
        let winding = |a: &Attack| a.out(far).zip(a.struck).is_some_and(|(o, s)| o.0 < s) && a.back < WARNED;
        let r2_off = all().filter(|(_, a)| winding(a)).count();
        let wait = all().filter(|(_, a)| winding(a)).map(|(_, a)| WARNED - a.back).sum::<u32>() as f32 / r2_off.max(1) as f32;
        let same = all().flat_map(|(_, a)| a.unseen().filter(move |h| a.out(far).is_some_and(|o| o.0 == h.tick))).count();
        say += &format!("\n  {far:.2} m: striking, {had_struck} of those lost had hurt somebody before; put off by {wait:.1} ticks in the middle of all; {same} unseen hurts where it was first so far off only in the tick of the hurt");
        // Offered to nobody but the same one again: the attack before was lost too, and that was no more than 4 s ago.
        let (mut last, mut again) = (BTreeMap::new(), 0);
        for (g, a) in all() {
            let was = last.insert((g, a.piece), a.out(far).map(|o| o.0)).flatten();
            again += (a.out(far).is_some() && was.is_some_and(|w| a.since < w + 4 * TICK_HZ)) as usize;
        }
        let mut most = (0, String::new());
        for g in games {
            for k in 0..MAX_PLAYERS as u8 {
                let of = g.1.iter().filter(|a| a.stands && a.out(far).is_some_and(|o| o.2 == k && o.3)).count();
                if of > most.0 {
                    most = (of, g.0.clone());
                }
            }
        }
        let rolls = gone().filter(|g| g.2 .3).count();
        let right = |a: &Attack, o: u32| a.hurt.iter().filter(|h| h.seen >= WARNED && h.tick >= o).count();
        let rights = gone().map(|(_, a, o)| right(a, o.0)).sum::<usize>();
        say += &format!(
            "\n  {far:.2} m: R1 cancels {}, {had} of them after they had hurt somebody; {rolls} by a roll, {:.2} a player and game, the most by one in a game {} ({}); second in a row of the same zombie {again}; hurts seen for 0.3 s that go with them {rights}; R2 cancels {}, puts off {}",
            part(gone().count()), rolls as f32 / 2.0 / n, most.0, most.1, part(r2_lost), part(r2_off)
        );
        for (name, r1) in [("R1", true), ("R2", false)] {
            let (mut none, mut later, mut left) = (0, 0, Vec::new());
            for (g, a) in all() {
                for h in a.unseen() {
                    match a.out(far).filter(|o| o.0 <= h.tick) {
                        Some(_) if r1 || a.shoved(far).is_some_and(|o| o <= h.tick) => none += 1,
                        // It strikes later, and is seen there before.
                        Some(_) if winding(a) => later += 1,
                        _ => left.push(format!(
                            "{g} tick {} ({:.2} m off, seen for {}, back for {})",
                            h.tick,
                            a.off.iter().filter(|o| o.0 <= h.tick).map(|o| o.1).fold(0.0, f32::max),
                            h.seen,
                            h.back
                        )),
                    }
                }
            }
            say += &format!(
                "\n    {name}, hurts seen under 0.3 s: {none} prevented, {later} with 0.3 s to see it after it is back, {} neither{}",
                left.len(),
                if far == 0.35 { format!(": {left:?}") } else { String::new() }
            );
        }
    }
    let far = 0.35;
    for (name, from, to) in [("over 0.5 s", 31, u32::MAX), ("0.3 to 0.5 s", 18, 30), ("under 0.3 s", 1, 17)] {
        let before = |a: &&Attack| a.out(far).zip(a.struck).is_some_and(|(o, s)| s > o.0 && (from..=to).contains(&(s - o.0)));
        let those: Vec<_> = all().map(|a| a.1).filter(before).collect();
        let hurt =
            |own: bool| those.iter().map(|a| a.hurt.iter().filter(|h| (a.out(far).unwrap().2 == h.player) == own).count()).sum::<usize>();
        say += &format!(
            "\n  first over {far} m off {name} before the blow: {} ({:.2} a game), hurt who did it {}, another {}",
            those.len(),
            those.len() as f32 / n,
            hurt(true),
            hurt(false)
        );
    }
    let never = all().filter(|a| a.1.out(far).is_some() && a.1.struck.is_none()).count();
    let during = all().filter(|a| a.1.out(far).zip(a.1.struck).is_some_and(|(o, s)| o.0 >= s)).count();
    say += &format!("\n  and {during} while striking, {never} that never struck");
    for own in [true, false] {
        let mut back: Vec<u32> = Vec::new();
        for (_, a) in all() {
            let by = a.off.last().map(|o| o.2);
            back.extend(a.unseen().filter(|h| (by == Some(h.player)) == own).map(|h| h.back));
        }
        back.sort_unstable();
        say += &format!("\n  hurts seen under 0.3 s, of {}: ticks back in place {back:?}", if own { "who pushed it" } else { "another" });
    }
    say
}

/// Goes along with a game, tick by tick.
#[derive(Default)]
pub struct Touches {
    tracks: BTreeMap<PieceId, Track>,
    rolled: [Option<u32>; MAX_PLAYERS],
    pub hits: Vec<Hit>,
    /// Blows that were struck while somebody shouldered or pushed their striker by more than 0.3 m.
    pub shouldered: usize,
    /// The same for more than 0.35 m.
    pub aside: usize,
    /// Every blow whose striker was moved as it struck.
    pub blows: Vec<Blow>,
    pub attacks: Vec<Attack>,
    /// Where every samurai was, tick by tick.
    stood: Vec<[Vec2; MAX_PLAYERS]>,
    pressed: [Pressed; MAX_PLAYERS],
    /// Ticks in which a samurai got more than a centimetre further than they go by themselves with nobody near: what is counted as a push and is none.
    pub alone: usize,
}

/// How bodies have moved a samurai.
#[derive(Default)]
struct Pressed {
    /// Where they were in the last tick, and how fast they went by themselves.
    was: Option<(Vec2, f32)>,
    /// In each of the last ticks: how much further they got than they go by themselves.
    by: Vec<Vec2>,
    /// The last tick in which that came to more than half a metre, and all the ticks for which it did.
    far: Option<u32>,
    ticks: u32,
}

/// So far bodies have to move a samurai within 0.3 s to count as having pushed them, in metres.
const PRESSED: f32 = 0.5;

impl Pressed {
    /// Whatever takes them further in a tick than their own speed does, at the beginning of it or at its end, is not their own way: a step, a roll, a jump, and
    /// going down after a blow all are a speed of theirs. Who goes round somebody no faster than they run has not been pushed.
    fn tick(&mut self, s: &sev_sim::Samurai, tick: u32) {
        let speed = s.vel.length();
        let was = self.was.replace((s.pos, speed));
        let is_gone = matches!(s.stance, Stance::Away { .. });
        let way = was.filter(|_| !is_gone).map_or(Vec2::ZERO, |w| s.pos - w.0);
        let own = was.map_or(0.0, |w| w.1.max(speed)) * DT;
        self.by.push(way.normalize_or_zero() * (way.length() - own - 1e-3).max(0.0));
        let since = self.by.len().saturating_sub(WARNED as usize);
        if self.by[since..].iter().sum::<Vec2>().length() > PRESSED {
            (self.far, self.ticks) = (Some(tick), self.ticks + 1);
        }
    }
}

impl Touches {
    /// For how many ticks every samurai had just been pushed that far.
    pub fn pressed(&self) -> [u32; MAX_PLAYERS] {
        std::array::from_fn(|k| self.pressed[k].ticks)
    }

    pub fn tick(&mut self, w: &World, events: &[Event]) {
        let tick = w.tick;
        for (k, s) in w.players.iter().enumerate() {
            let (roll, slide) = (tune::roll_time(w.place), tune::roll_slide(w.place));
            if matches!(s.stance, Stance::Roll { t, .. } if t < roll + slide) {
                self.rolled[k] = Some(tick);
            }
        }
        let mut stood = [Vec2::ZERO; MAX_PLAYERS];
        for (at, s) in stood.iter_mut().zip(&w.players) {
            *at = s.pos;
        }
        self.stood.push(stood);
        for p in &w.pieces {
            let track = self.tracks.entry(p.id).or_default();
            // A blow is over when it strikes no longer, or strikes anew.
            let t = match p.mind {
                Mind::Strike { t, .. } => Some(t),
                _ => None,
            };
            if t.is_none_or(|t| t == 0.0) {
                // Whom an earlier blow hurt has nothing to do with this one.
                let hurt = std::mem::take(&mut track.hurt);
                if track.striking > 0.0 {
                    self.blows.extend(track.attack.map(|attack| Blow { attack, far: track.striking, hurt }));
                    track.striking = 0.0;
                }
            }
            track.attack = t.map(|_| p_attack(p));
            let attacks = matches!(p.mind, Mind::WindUp { .. } | Mind::Strike { .. });
            if !attacks || !track.attacks || track.seen + 1 != tick {
                (track.pushed, track.moved, track.striking) = (None, 0.0, 0.0);
                (track.place, track.since) = (p.pos, tick);
                (track.now, track.back) = (None, None);
                if matches!(p.mind, Mind::WindUp { .. }) {
                    let run = is_charge(p_attack(p)) || p_attack(p) == AttackKind::Slam;
                    let stands = !run && p.kind != ZombieKind::Rammer;
                    track.now = Some(self.attacks.len());
                    self.attacks.push(Attack {
                        piece: p.id,
                        stands,
                        since: tick,
                        struck: None,
                        off: Vec::new(),
                        back: 0,
                        from: p.pos,
                        shoved: Vec::new(),
                        hurt: Vec::new(),
                    });
                }
            } else if let Some(&(_, was)) = track.was.last() {
                let by = (p.pos - was - p.vel * DT).length();
                // A run begins where its line does, wherever its runner was seen last.
                if by > 1e-3 && !is_charge(p_attack(p)) {
                    // By whom is not to be had from the events: of those there is one in 0.4 s at the most.
                    let near = |k: &usize| w.players[*k].pos.distance(p.pos);
                    let who = (0..w.players.len()).filter(|k| w.players[*k].connected).min_by(|a, b| near(a).total_cmp(&near(b)));
                    track.pushed = who.filter(|k| near(k) < 1.5).map(|k| k as u8).or(track.pushed);
                    track.moved += by;
                    let before = track.striking;
                    track.striking += if matches!(p.mind, Mind::Strike { .. }) { by } else { 0.0 };
                    let past = |far: f32| (before <= far && track.striking > far) as usize;
                    self.shouldered += past(0.3);
                    self.aside += past(0.35);
                }
            }
            let firm = match p.mind {
                Mind::WindUp { t, total, .. } if total - t <= tune::STEP_BACK + 1e-3 => Some(false),
                Mind::Strike { .. } => Some(true),
                _ => None,
            };
            for (k, s) in w.players.iter().enumerate() {
                let meets = p.pos.distance(s.pos) < radius_of(p.shape) + SAMURAI_RADIUS + 0.05;
                if let Some(strikes) = firm.filter(|_| meets && self.rolled[k] == Some(tick)) {
                    track.met[k] = Some((tick, strikes));
                }
            }
            if let Some(attack) = track.now.map(|n| &mut self.attacks[n]).filter(|_| attacks) {
                let by = track.pushed.unwrap_or(0);
                let rolled = self.rolled[by as usize].is_some_and(|t| t + 8 >= tick);
                let off = drawn_from(p).distance(track.place);
                if off > attack.off.last().map_or(BACK, |o| o.1) {
                    attack.off.push((tick, off, by, rolled));
                }
                if matches!(p.mind, Mind::WindUp { .. }) {
                    track.back = if off <= BACK { track.back.or(Some(tick)) } else { None };
                } else {
                    if attack.struck.is_none() {
                        (attack.struck, attack.back) = (Some(tick), track.back.map_or(0, |b| tick - b));
                        attack.from = drawn_from(p);
                    }
                    let off = drawn_from(p).distance(attack.from);
                    if off > attack.shoved.last().map_or(BACK, |o| o.1) {
                        attack.shoved.push((tick, off));
                    }
                }
            }
            (track.attacks, track.seen) = (attacks, tick);
            track.was.push((tick, p.pos));
            if track.was.len() > 4 * WARNED as usize {
                track.was.drain(..2 * WARNED as usize);
            }
        }
        for e in events {
            let (Event::Hurt { player, piece, .. } | Event::Tripped { player, piece }) = *e else {
                continue;
            };
            let Some(p) = w.pieces.iter().find(|p| p.id == piece) else {
                continue;
            };
            let me = w.players[player as usize].pos;
            let Some(track) = self.tracks.get_mut(&piece) else { continue };
            let pushed = match track.pushed {
                _ if track.moved <= MOVED => Pushed::ByNobody,
                Some(k) if k == player => Pushed::ByWhomItHurts,
                Some(_) => Pushed::ByAPartner,
                None => Pushed::ByNobody,
            };
            track.hurt.push((pushed, track.striking));
            let stood = &self.stood;
            let on_end = |by: &dyn Fn(usize) -> Vec2| {
                let those = track.was.iter().rev().enumerate().take(tick as usize - track.since as usize + 1);
                those.take_while(|(n, was)| stood.len() > *n && touches_from(p, was.1, by(*n))).count() as u32
            };
            let seen = [on_end(&|_| me), on_end(&|n| stood[stood.len() - 1 - n][player as usize])];
            if let Some(n) = track.now {
                self.attacks[n].hurt.push(Harm { tick, player, seen: seen[0], back: track.back.map_or(0, |b| tick - b) });
            }
            let before = track.was.iter().rev().find(|t| t.0 + WARNED <= tick).map(|t| t.1);
            let from = drawn_from(p);
            let charge = is_charge(p_attack(p)) || p_attack(p) == AttackKind::Slam;
            self.hits.push(Hit {
                tick,
                player,
                piece,
                kind: p.kind,
                attack: p_attack(p),
                touched: touches(p, w, from, me),
                misses: misses_by(p, w, from, me),
                began: touches(p, w, if charge { p.pos } else { Vec2::new(p.timer, p.timer2) }, me),
                // The line of a run and the circle of a slam lie on the floor, and stay there.
                warned: charge || before.into_iter().chain([track.place]).any(|b| touches_from(p, b, me)),
                pushed,
                seen,
                wound: tick - track.since,
                moved: track.moved,
                moved_striking: track.striking,
                met_firm: {
                    let rolled = self.rolled[player as usize];
                    let of_it = |m: &(u32, bool)| rolled.is_some_and(|r| m.0 <= r && r - m.0 < 60);
                    track.met[player as usize].filter(of_it).map(|m| m.1)
                },
                since_pressed: self.pressed[player as usize].far.map(|t| tick - t),
                since_roll: self.rolled[player as usize].map(|t| tick - t),
            });
        }
        for (pressed, s) in self.pressed.iter_mut().zip(&w.players) {
            pressed.tick(s, tick);
            let is_near = |p: &Piece| p.pos.distance(s.pos) < radius_of(p.shape) + SAMURAI_RADIUS + 0.5;
            let moved = pressed.by.last().is_some_and(|b| b.length() > 0.01);
            self.alone += (moved && !w.pieces.iter().any(is_near)) as usize;
        }
    }
}

/// Whether the area of this blow, struck from `from`, takes in `me`, however far the blow has got.
pub fn touches_from(p: &Piece, from: Vec2, me: Vec2) -> bool {
    footprint_hits(attack_shape(p_attack(p), p.kind).1, from, p.aim, me, f32::MAX)
}

/// Hurts within 0.3 s after a roll by somebody the roll had met while they stood firm, and for how many ticks it could be seen that the blow would come there.
pub fn after_meeting_firm(hits: &[Hit], games: usize) -> String {
    let soon = || hits.iter().filter(|h| h.since_roll.is_some_and(|t| (1..=WARNED).contains(&t)));
    let floor = |h: &Hit| is_charge(h.attack) || h.attack == AttackKind::Slam;
    let mut say = format!("{} hurts within 0.3 s after a roll in {games} games", soon().count());
    for (name, struck) in [("in the last 0.15 s of the wind-up", false), ("striking", true)] {
        let those: Vec<_> = soon().filter(|h| h.met_firm == Some(struck)).collect();
        let mut seen: Vec<_> = those.iter().filter(|h| !floor(h)).map(|h| h.seen[0]).collect();
        seen.sort_unstable();
        let mut after: Vec<_> = those.iter().map(|h| h.since_roll.unwrap()).collect();
        after.sort_unstable();
        let marked = those.iter().filter(|h| floor(h)).count();
        say += &format!("\n  by one that the roll met {name}: {} ({marked} with a mark on the floor), so many ticks after the roll {after:?}, seen to come there for ticks {seen:?}", those.len());
    }
    say
}

/// Hurts within 0.3 s of bodies having pushed whoever is hurt by more than half a metre.
pub fn after_a_push(hits: &[Hit]) -> String {
    let mut say = String::from("hurts within 0.3 s of having been pushed by bodies by more than 0.5 m within 0.3 s:");
    for k in 0..MAX_PLAYERS as u8 {
        let all = hits.iter().filter(|h| h.player == k);
        let those: Vec<_> = all.clone().filter(|h| h.since_pressed.is_some_and(|t| t <= WARNED)).collect();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        those.iter().for_each(|h| *kinds.entry(format!("{:?} of a {:?}", h.attack, h.kind)).or_default() += 1);
        if all.clone().count() > 0 {
            say += &format!(" samurai {k}: {} of {}, {kinds:?};", those.len(), all.count());
        }
    }
    say
}

/// The figures of many hits in a line.
pub fn told(hits: &[Hit]) -> String {
    let count = |f: &dyn Fn(&Hit) -> bool| hits.iter().filter(|h| f(h)).count();
    let mut kinds: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    for h in hits {
        let k = kinds.entry(format!("{:?}", h.attack)).or_default();
        (k[0], k[1]) = (k[0] + 1, k[1] + !h.touched as usize);
    }
    let after: Vec<_> = hits.iter().filter(|h| h.is_after_a_roll()).collect();
    let mut ticks = [[0; 2]; AFTER_A_ROLL as usize + 1];
    for h in &after {
        ticks[h.since_roll.unwrap() as usize][!h.touched as usize] += 1;
    }
    let unwarned = |who: Pushed| count(&|h| h.touched && !h.warned && h.pushed == who);
    format!(
        "{} hurts: touched as drawn {}, not {} (by {:.2} m at the most); asked from where the blow began: not {}; both say yes {}, only as drawn {}, only from where it began {}, neither {} | by each attack, and not touched: {kinds:?} | within {AFTER_A_ROLL} ticks after a roll by one who was moved: {}, not touched {}; tick by tick, touched and not: {ticks:?} | touched but not to be seen 0.3 s before: moved by whom it hurts {}, by a partner {}, by nobody {}",
        hits.len(),
        count(&|h| h.touched),
        count(&|h| !h.touched),
        hits.iter().filter(|h| !h.touched).map(|h| h.misses).fold(0.0, f32::max),
        count(&|h| !h.began),
        count(&|h| h.touched && h.began),
        count(&|h| h.touched && !h.began),
        count(&|h| !h.touched && h.began),
        count(&|h| !h.touched && !h.began),
        after.len(),
        after.iter().filter(|h| !h.touched).count(),
        unwarned(Pushed::ByWhomItHurts),
        unwarned(Pushed::ByAPartner),
        unwarned(Pushed::ByNobody),
    )
}
