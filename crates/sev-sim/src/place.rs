//! What a place does by the clock, as pure functions of the ticks played: host, guest, stage and HUD agree without sending anything.

use crate::arena::Arena;
use crate::director::secs;
use crate::tune::*;
use crate::types::*;
use glam::Vec2;

/// How thick the steam is in each quarter of the bathhouse's ring, 0 to 1. One quarter at a time, two from act 2.
pub fn steam(ticks: u32) -> [f32; 4] {
    let mut thick = [0.0f32; 4];
    let (from, hold, thicken) = (secs(STEAM_FROM), secs(STEAM_HOLD), secs(STEAM_THICKEN));
    let Some(since) = ticks.checked_sub(from) else { return thick };
    let (slot, into) = (since / hold, since % hold);
    let rise = (into as f32 / thicken as f32).min(1.0);
    let mut fill = |slot: u32, how: f32| {
        let pair = from + slot * hold >= secs(ACTS[2]);
        for k in 0..=pair as u32 {
            let q = &mut thick[((slot + 2 * k) % 4) as usize];
            *q = q.max(how);
        }
    };
    fill(slot, rise);
    if slot > 0 {
        fill(slot - 1, 1.0 - rise);
    }
    thick
}

/// How thick the steam is at a spot in the bathhouse. The quarters of [`steam`] are north-west, north-east, south-east and south-west of
/// the middle; there is none over the pool, bridges included. Only meaningful in [`Place::Bath`].
pub fn steam_at(ticks: u32, pos: Vec2) -> f32 {
    let pools = &Arena::of(Place::Bath).pools;
    let min = pools.iter().fold(Vec2::MAX, |a, p| a.min(p.min));
    let max = pools.iter().fold(Vec2::MIN, |a, p| a.max(p.max));
    if pos.cmpge(min).all() && pos.cmple(max).all() {
        return 0.0;
    }
    let quarter = match (pos.x < 0.0, pos.y < 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    steam(ticks)[quarter]
}

/// A tunnel on its way or passing over the train.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tunnel {
    /// Seconds of warning left before the beam sets off; zero once it has.
    pub until_beam: f32,
    /// Where the beam is along X. It waits at the front until it sets off.
    pub beam_x: f32,
}

/// The tunnel at this moment, from its horn until the beam has left the back of the train.
pub fn tunnel(ticks: u32) -> Option<Tunnel> {
    let mut horn = secs(TUNNEL_FROM);
    if ticks < horn {
        return None;
    }
    loop {
        let early = horn + secs(TUNNEL_EVERY.0);
        let next = if early < secs(ACTS[2]) { early } else { horn + secs(TUNNEL_EVERY.1) };
        if ticks < next {
            break;
        }
        horn = next;
    }
    let bounds = &Arena::of(Place::Train).bounds;
    let since = (ticks - horn) as f32 * DT;
    let beam_x = bounds.min.x + BEAM_SPEED * (since - TUNNEL_WARNING).max(0.0);
    (beam_x <= bounds.max.x).then_some(Tunnel { until_beam: (TUNNEL_WARNING - since).max(0.0), beam_x })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_comes_one_quarter_at_a_time_and_then_two() {
        assert_eq!(steam(secs(19.9)), [0.0; 4]);
        assert_eq!(steam(secs(21.0)), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(steam(secs(25.0)), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(steam(secs(31.0)), [0.5, 0.5, 0.0, 0.0]);
        for t in secs(STEAM_FROM + STEAM_HOLD)..secs(ACTS[2]) {
            assert!((steam(t).iter().sum::<f32>() - 1.0).abs() < 1e-5, "{t}");
        }
        for t in secs(ACTS[2] + STEAM_THICKEN)..secs(NIGHT_LENGTH) {
            assert!((steam(t).iter().sum::<f32>() - 2.0).abs() < 1e-5, "{t}");
        }
    }

    #[test]
    fn a_tunnel_sounds_its_horn_then_sweeps_from_front_to_back() {
        assert_eq!(tunnel(secs(29.9)), None);
        assert_eq!(tunnel(secs(30.0)), Some(Tunnel { until_beam: 2.5, beam_x: -27.0 }));
        let swept = tunnel(secs(34.5)).unwrap();
        assert!(swept.until_beam == 0.0 && (swept.beam_x - 1.0).abs() < 1e-3, "{swept:?}");
        assert_eq!(tunnel(secs(40.0)), None);
        let horns: Vec<u32> = (1..secs(NIGHT_LENGTH)).filter(|&t| tunnel(t).is_some() && tunnel(t - 1).is_none()).collect();
        let at = [30, 54, 78, 102, 126, 150, 174, 192, 210, 228, 246, 264, 282];
        assert_eq!(horns, at.map(|s| s * TICK_HZ));
    }
}
