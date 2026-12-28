//! Mark 6: two seconds after the last change of a piece the phone that joined shows it as the host has it.

use super::made::{Crowd, TICKS};
use super::net::*;
use crate::numbers::State;
use crate::Carrier;
use sev_sim::{Parts, Piece, PieceId, Scenario, World, ZombieKind};
use std::collections::{BTreeMap, BTreeSet};

/// With whose it is.
type Looks = (ZombieKind, ZombieKind, PieceId, Parts, State);

fn looks(p: &Piece) -> Looks {
    (
        p.kind,
        p.legs,
        p.origin,
        p.parts,
        State::of(&p.mind, p.homeward),
    )
}

fn ids(world: &World) -> Vec<PieceId> {
    let mut ids: Vec<PieceId> = world.pieces.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids
}

/// Ticks after which there is no excuse any more.
const SOON: u32 = 120;

/// Slashing in a full place, and a crowd in which parts come off, run home and are put on again, over every link: of everybody who has been the same for two seconds the partner sees the kind, the legs, the
/// parts and what they do, and nobody who has been gone for as long.
#[test]
fn two_seconds_after_a_change_both_see_the_same() {
    let mut all = Vec::new();
    for (carrier, weather, name) in [
        (Carrier::Wifi, CALM, "good Wi-Fi"),
        (Carrier::Wifi, ROUGH, "bad Wi-Fi"),
        (Carrier::Bluetooth, RADIO, "Bluetooth"),
        (Carrier::Bluetooth, POOR, "poor Bluetooth"),
    ] {
        let (mut compared, mut gone, mut changes, mut exact) = (0, 0, 0, 0);
        // Pictures with somebody too many or too few: how many, how many one after the other at most, and the first.
        let (mut wrong, mut running, mut longest, mut first) = (0, 0, 0, None);
        // How each was last seen on the host, and since when. `None` for one that is gone.
        let mut known: BTreeMap<PieceId, (Option<Looks>, u32)> = BTreeMap::new();
        for (scenario, crowd) in [
            (Scenario::Stress, None),
            (Scenario::Quiet, Some(Crowd::Real)),
        ] {
            known.clear();
            // Whoever was gone and is there again: the made crowd leaves some out when it is full. The rules never bring anybody back.
            let mut again: BTreeSet<PieceId> = BTreeSet::new();
            let mut told: BTreeMap<u32, Vec<PieceId>> = BTreeMap::new();
            script(|s| {
                *s = Script {
                    no_knockdowns: true,
                    fill_to: 96 * crowd.is_none() as usize,
                    harmless: crowd.is_some(),
                    crowd,
                    ..Default::default()
                }
            });
            let mut duo = Duo::new(60, weather, carrier, config(scenario));
            duo.play();
            duo.pass(1.0);
            // As far as the film goes: backwards, limbs would be there before they come off.
            let ticks = if crowd.is_some() {
                TICKS as u32 - 5
            } else {
                2400
            };
            while duo.host.world().tick < ticks {
                duo.pass(1.0 / 120.0);
                let host = duo.host.world();
                // The host's own list is in no order: whoever joins another or crumbles leaves a gap that the last one fills.
                let here: BTreeMap<PieceId, Looks> =
                    host.pieces.iter().map(|p| (p.id, looks(p))).collect();
                for (id, last) in &mut known {
                    let now = here.get(id).copied();
                    if last.0 != now {
                        if last.0.is_none() {
                            again.insert(*id);
                        }
                        *last = (now, host.tick);
                        changes += 1;
                    }
                }
                for p in &host.pieces {
                    known.entry(p.id).or_insert((Some(looks(p)), host.tick));
                }
                let guest = duo.guest.world();
                // Between two that have come whole nobody is seen who is in neither, and nobody is missing who is in both.
                told.entry(host.tick).or_insert_with(|| ids(host));
                let replica = &duo.guest.session.guest_for_tests().replica;
                let both = replica.between();
                let both = both.and_then(|(a, b)| told.get(&a).zip(told.get(&b)));
                if let Some((before, after)) = both {
                    let seen = ids(guest);
                    let is_in = |ids: &[PieceId], id| ids.binary_search(id).is_ok();
                    let odd = seen
                        .iter()
                        .filter(|id| !again.contains(id))
                        .find(|id| !is_in(before, id) && !is_in(after, id));
                    let missing = before
                        .iter()
                        .find(|id| is_in(after, id) && !is_in(&seen, id));
                    exact += 1;
                    if (odd, missing) == (None, None) {
                        running = 0;
                    } else {
                        (wrong, running) = (wrong + 1, running + 1);
                        longest = longest.max(running);
                        first.get_or_insert((host.tick, odd.copied(), missing.copied()));
                    }
                }
                for (id, (was, since)) in &known {
                    if host.tick - since < SOON {
                        continue;
                    }
                    let at = guest.pieces.binary_search_by_key(id, |p| p.id);
                    let seen = at.ok().map(|i| looks(&guest.pieces[i]));
                    assert_eq!(seen, *was, "{name}, tick {}: piece {id}", host.tick);
                    (compared, gone) = (compared + 1, gone + was.is_none() as u32);
                }
            }
            assert!(crowd.is_some() || again.is_empty(), "{name}: {again:?}");
        }
        println!("{name}: {changes} changes, {compared} compared, {gone} of them gone; of {exact} pictures {wrong} with one too many or too few, at most {longest} one after the other");
        all.push((name, wrong, longest, first));
        assert!(changes > 500 && compared > 20_000 && gone > 1000 && exact > 2000);
    }
    // Told at the end, so that all links are looked at.
    assert!(
        all.iter().all(|a| a.1 == 0),
        "one too many or too few: {all:?}"
    );
}
