//! What one partner is sent in a second in the fullest place there is: mark 11.

use super::made::{Crowd, FULL};
use super::net::*;
use crate::Carrier;
use sev_sim::Scenario;

const SECONDS: f64 = 15.0;

/// kB a second to each of the partners.
fn sent(crowd: Crowd, carrier: Carrier, weather: Weather, partners: usize) -> f64 {
    script(|s| {
        *s = Script {
            harmless: true,
            crowd: Some(crowd),
            ..Default::default()
        }
    });
    let bytes = if partners == 1 {
        let mut duo = Duo::new(90, weather, carrier, config(Scenario::Quiet));
        duo.play();
        duo.pass(3.0);
        assert!(duo.guest.world().pieces.len() >= FULL - 60);
        let before = duo.host.session.stats().bytes_out;
        duo.pass(SECONDS);
        duo.host.session.stats().bytes_out - before
    } else {
        let mut party = Party::new(1 + partners, 90, weather, config(Scenario::Quiet));
        party.play();
        party.pass(3.0);
        let before = party.phones[0].session.stats().bytes_out;
        party.pass(SECONDS);
        party.phones[0].session.stats().bytes_out - before
    };
    let each = bytes as f64 / SECONDS / 1000.0 / partners as f64;
    let way = weather.latency * 1000.0;
    println!("{crowd:?}, {carrier:?}, {way:.0} ms, {partners} partners: {each:.2} kB/s to each");
    each
}

/// These crowds, over the links that the marks are for.
fn all(crowds: &[Crowd]) -> Vec<(Crowd, Carrier, usize, f64)> {
    let mut found = Vec::new();
    for &crowd in crowds {
        for (carrier, weather, partners) in [
            (Carrier::Bluetooth, CALM, 1),
            (Carrier::Bluetooth, RADIO, 1),
            (Carrier::Wifi, CALM, 1),
            (Carrier::Wifi, ROUGH, 1),
            (Carrier::Wifi, CALM, 3),
        ] {
            let each = sent(crowd, carrier, weather, partners);
            found.push((crowd, carrier, partners, each));
        }
    }
    found
}

fn within_the_mark(crowds: &[Crowd]) {
    for (crowd, carrier, partners, each) in all(crowds) {
        let most = match carrier {
            Carrier::Bluetooth => 25.0,
            Carrier::Wifi => 45.0,
        };
        assert!(
            each <= most,
            "{crowd:?}, {carrier:?}, {partners} partners: {each} kB/s"
        );
    }
}

/// With the lines and circles that the rules announced in those games.
#[test]
fn a_hundred_and_eighty_pieces_are_told() {
    within_the_mark(&[Crowd::Real, Crowd::Worst]);
}

/// The worst made by hand, and with it as many lines and circles as two samurai can have about them: eight, each new every second.
#[test]
fn so_are_eight_lines_on_top_of_the_worst() {
    within_the_mark(&[Crowd::Marked]);
}
