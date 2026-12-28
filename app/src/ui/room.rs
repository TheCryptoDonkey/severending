//! The room: a card for every place in it, what is to be played, and Ready or Start.

use super::menus::{self, Cmd, CLOSED_LINE};
use super::where_to;
use super::*;
use egui::{vec2, Align2, Color32, Rect};
use sev_net::{Carrier, Seat, View};
use sev_sim::{Scenario, MAX_PLAYERS};

/// How many a room holds.
pub fn capacity(carrier: Carrier) -> usize {
    match carrier {
        Carrier::Wifi => MAX_PLAYERS,
        Carrier::Bluetooth => 2,
    }
}

/// The part of a made-up name that somebody is called by: "Heron".
pub fn short_name(name: &str) -> &str {
    name.rsplit(' ').next().unwrap_or(name)
}

/// The card turned over: nothing goes until the second tap.
fn ask(ui: &mut Ui, rect: Rect, seat: &Seat, index: u8, out: &mut Vec<Cmd>) {
    let r = ui.panel(rect);
    let button = |from_bottom: f32| {
        Rect::from_center_size(
            egui::pos2(r.center().x, r.bottom() - from_bottom),
            vec2(r.width() - 16.0, 48.0),
        )
    };
    // Keep is in the middle of the card, so that a second tap in the same place keeps.
    let (keep, remove) = (button(79.0), button(28.0));
    // One line: there is no room above the buttons for two.
    fitted(
        &ui.p,
        egui::pos2(r.center().x, (r.top() + keep.top()) * 0.5),
        Align2::CENTER_CENTER,
        &format!("Remove {}?", short_name(&seat.guest.name)),
        display(14.0),
        Palette::CREAM,
        r.width() - 8.0,
    );
    if ui.button(keep, "Keep", Kind::Primary) {
        out.push(Cmd::Keep);
    }
    if ui.button(remove, "Remove", Kind::Plain) {
        out.push(Cmd::Remove(index));
    }
}

/// What a seat is doing, as its card says it.
pub fn state(seat: &Seat, me: bool) -> (&'static str, Color32) {
    if seat.gone {
        ("Has left", Palette::AMBER)
    } else if !seat.connected {
        ("Lost contact", Palette::AMBER)
    } else if seat.ready {
        ("Ready", Palette::LIME)
    } else if me {
        ("You", Palette::MUTED)
    } else {
        ("Not ready", Palette::MUTED)
    }
}

fn card(ui: &Ui, rect: Rect, seat: Option<&Seat>, index: usize, me: bool) {
    let r = ui.panel(rect);
    let col = seat_colour(index);
    let h = r.height();
    let radius = (r.width() * 0.25)
        .min(h * 0.17 / text_scale().sqrt())
        .min(40.0);
    let c = egui::pos2(r.center().x, r.top() + 8.0 + radius);
    let wide = r.width() - 12.0;
    let line_at = egui::pos2(c.x, r.bottom() - 6.0 - 11.0 * text_scale());
    // The name has what is between the sign and the line under it.
    let name_at = egui::pos2(c.x, (c.y + radius + line_at.y - 9.0 * text_scale()) * 0.5);
    match seat {
        Some(s) => {
            glow(&ui.p, c, radius * 1.8, radius * 1.8, alpha(col, 0.35));
            crest::seat_badge(&ui.p, c, radius, index, col);
            stacked(
                &ui.p,
                name_at,
                &s.guest.name,
                display(17.0),
                Palette::CREAM,
                wide,
            );
            let (label, colr) = state(s, me);
            fitted(
                &ui.p,
                line_at,
                Align2::CENTER_CENTER,
                label,
                bold(14.0),
                colr,
                wide,
            );
        }
        None => {
            crest::seat_ring(&ui.p, c, radius, index, alpha(col, 0.55), 3.0);
            crest::seat_emblem(
                &ui.p,
                c,
                radius * 0.5,
                index,
                alpha(col, 0.3),
                Palette::PANEL,
            );
            fitted(
                &ui.p,
                name_at,
                Align2::CENTER_CENTER,
                "Empty",
                display(19.0),
                Palette::MUTED,
                wide,
            );
            fitted(
                &ui.p,
                line_at - vec2(0.0, 7.0),
                Align2::CENTER_CENTER,
                "Play nearby,",
                body(12.0),
                Palette::MUTED,
                wide,
            );
            fitted(
                &ui.p,
                line_at + vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                "then Join",
                body(12.0),
                Palette::MUTED,
                wide,
            );
        }
    }
}

/// Names as they are listed: "A", "A and B", or how many.
fn listed(names: &[&str], short: bool) -> String {
    let one = |n: &str| if short { short_name(n) } else { n }.to_string();
    match names {
        [a] => one(a),
        [a, b] => format!("{} and {}", one(a), one(b)),
        _ => format!("{} players", names.len()),
    }
}

/// The one line above the button: who is missing, whether play can start and what to do. The flag says
/// that nobody is being waited for.
pub fn status(
    view: &View,
    can_remove: bool,
    joined: Option<&str>,
    note: Option<&str>,
    short: bool,
) -> (String, bool) {
    let me = view.me as usize;
    if view.seats.iter().filter(|s| !s.gone).count() < 2 {
        let line = note.unwrap_or("Waiting for somebody to join");
        return (line.to_string(), false);
    }
    let others = || {
        view.seats
            .iter()
            .enumerate()
            .filter(move |(i, s)| *i != me && !s.gone)
    };
    let names = |v: &[&Seat]| -> Vec<String> { v.iter().map(|s| s.guest.name.clone()).collect() };
    let say = |v: &[String]| listed(&v.iter().map(String::as_str).collect::<Vec<_>>(), short);
    let lost: Vec<&Seat> = others()
        .filter(|(_, s)| !s.connected)
        .map(|(_, s)| s)
        .collect();
    if !lost.is_empty() {
        let who = say(&names(&lost));
        let one = lost.len() == 1;
        let has = if one { "has" } else { "have" };
        let what = match (can_remove && me == 0, one) {
            (true, true) => "Wait, or tap their card to remove them",
            (true, false) => "Wait, or tap a card to remove one",
            (false, _) => "Waiting for them to come back",
        };
        return (format!("{who} {has} lost contact. {what}"), false);
    }
    if let Some((_, s)) = others().find(|(_, s)| !s.ready && joined == Some(&s.guest.name)) {
        let who = say(std::slice::from_ref(&s.guest.name));
        return (format!("{who} has just joined, not ready yet"), false);
    }
    let mine = view.seats.get(me).is_some_and(|s| s.ready);
    // The host is ready by pressing Start, so no guest waits for them to press Ready.
    let waiting: Vec<&Seat> = others()
        .filter(|(i, s)| !s.ready && (me == 0 || *i != 0))
        .map(|(_, s)| s)
        .collect();
    let who = say(&names(&waiting));
    if me != 0 && !mine {
        let line = if waiting.is_empty() {
            "Press “I'm ready” when you are".to_string()
        } else {
            let are = if waiting.len() == 1 { "is" } else { "are" };
            format!("Press “I'm ready”. {who} {are} not ready either")
        };
        return (line, false);
    }
    if !waiting.is_empty() {
        return (format!("Waiting for {who} to press Ready"), false);
    }
    let line = match view.seats.first() {
        _ if me == 0 && !mine => "Everybody is ready. Press Start".to_string(),
        Some(host) if !host.ready => {
            let name = say(std::slice::from_ref(&host.guest.name));
            format!("Everybody is ready. Waiting for {name} to press Start")
        }
        _ => "Everybody is ready".to_string(),
    };
    (line, true)
}

/// What the button says and whether it can be pressed. A guest is always able to; the host's Start waits
/// for everybody who is still here, which is what the line above it says.
pub fn action(view: &View) -> (&'static str, bool) {
    let me = view.me as usize;
    if view.seats.get(me).is_some_and(|s| s.ready) {
        return ("Not ready after all", true);
    }
    if me != 0 {
        return ("I'm ready", true);
    }
    let mut others = view
        .seats
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != me && !s.gone)
        .peekable();
    let can = others.peek().is_some() && others.all(|(_, s)| s.ready && s.connected);
    ("Start", can)
}

pub struct RoomIn<'a> {
    pub view: &'a View,
    pub carrier: Carrier,
    pub note: Option<&'a str>,
    /// Endless has been opened in the chosen place.
    pub endless_open: bool,
    /// The host may take somebody's place away, and the seat being asked about.
    pub can_remove: bool,
    pub asking: Option<u8>,
    /// Somebody who has only just come in.
    pub joined: Option<&'a str>,
}

pub fn lobby(ui: &mut Ui, o: &RoomIn) -> Vec<Cmd> {
    let mut out = Vec::new();
    let view = o.view;
    menus::scrim(ui, 0.74);
    menus::heading(ui, "The room");
    if ui.back() {
        out.push(Cmd::Back);
    }
    let safe = ui.safe;
    let cx = safe.center().x;
    let most = capacity(o.carrier).max(view.seats.len());
    // Beside the heading, so that the height goes to the cards and to what there is to do.
    let corner = |ui: &Ui, y: f32, s: &str| {
        fitted(
            &ui.p,
            egui::pos2(safe.right() - 14.0, safe.top() + y),
            Align2::RIGHT_CENTER,
            s,
            bold(12.0),
            Palette::MUTED,
            safe.width() * 0.5 - 130.0,
        );
    };
    match o.carrier {
        Carrier::Wifi => corner(ui, 22.0, &format!("Wi-Fi: room for {most}")),
        Carrier::Bluetooth => corner(ui, 22.0, "Bluetooth: 2 only"),
    }
    if o.can_remove && view.seats.len() > 1 {
        corner(ui, 42.0, "Tap a card to remove");
    }
    // Cards take what the choice, the line and the button leave them.
    let top = safe.top() + 62.0;
    let h = (safe.bottom() - 165.0 - top).min(184.0);
    let gap = 10.0;
    let w = ((safe.width() - 28.0 - gap * (most as f32 - 1.0)) / most as f32).min(210.0);
    let full = w * most as f32 + gap * (most as f32 - 1.0);
    for i in 0..most {
        let at = egui::pos2(cx - full * 0.5 + i as f32 * (w + gap), top);
        let rect = Rect::from_min_size(at, vec2(w, h));
        let seat = view.seats.get(i);
        let me = view.me as usize == i;
        match seat {
            Some(s) if o.asking == Some(i as u8) => ask(ui, rect, s, i as u8, &mut out),
            _ => {
                card(ui, rect, seat, i, me);
                if o.can_remove
                    && !me
                    && seat.is_some_and(|s| !s.gone)
                    && ui.touch(id_of(&format!("remove{i}")), rect).0
                {
                    out.push(Cmd::AskRemove(i as u8));
                }
            }
        }
    }

    let row_y = safe.bottom() - 133.0;
    let host = view.me == 0;
    let place = view.config.place;
    let endless = view.config.scenario == Scenario::Run;
    let chip = Rect::from_center_size(egui::pos2(cx - 134.0, row_y), vec2(232.0, 50.0));
    let choice = Rect::from_center_size(egui::pos2(cx + 134.0, row_y), vec2(262.0, 50.0));
    if host {
        let (click, a) = ui.touch(id_of("where"), chip);
        let face = ui.slab(
            chip,
            mix(Palette::PANEL_HI, Color32::WHITE, a * 0.15),
            Palette::INK,
            a,
        );
        where_to::swatch(ui, face.left_center() + vec2(24.0, 0.0), 11.0, place);
        fitted(
            &ui.p,
            face.center() + vec2(6.0, 0.0),
            Align2::CENTER_CENTER,
            where_to::name(place),
            display(18.0),
            Palette::CREAM,
            chip.width() - 84.0,
        );
        text(
            &ui.p,
            face.right_center() - vec2(16.0, 2.0),
            Align2::RIGHT_CENTER,
            "›",
            display(26.0),
            Palette::CREAM,
        );
        if click {
            out.push(Cmd::WhereTo);
        }
        if let Some(e) = menus::mode_choice(ui, choice, endless, o.endless_open) {
            out.push(Cmd::Mode(e));
        }
    } else {
        for r in [chip, choice] {
            ui.p.rect_filled(r, 14.0, alpha(Palette::INK, 0.85));
        }
        where_to::swatch(ui, chip.left_center() + vec2(24.0, 0.0), 11.0, place);
        fitted(
            &ui.p,
            chip.center() + vec2(14.0, 0.0),
            Align2::CENTER_CENTER,
            where_to::name(place),
            display(18.0),
            Palette::CREAM,
            chip.width() - 60.0,
        );
        fitted(
            &ui.p,
            choice.center(),
            Align2::CENTER_CENTER,
            if endless {
                "Endless"
            } else {
                "A night: five minutes"
            },
            display(18.0),
            Palette::LIME,
            choice.width() - 20.0,
        );
    }

    // Who is missing and what to do, in full names where they fit.
    let wide = safe.width() - 40.0;
    let font = body(14.0);
    let line = |short| status(view, o.can_remove, o.joined, o.note, short);
    let (mut said, good) = line(false);
    if width_of(&ui.p, &said, &font) > wide {
        said = line(true).0;
    }
    let font = fit(&ui.p, &said, font, wide);
    let at = egui::pos2(cx, safe.bottom() - 76.0);
    let w = width_of(&ui.p, &said, &font);
    ui.p.rect_filled(
        Rect::from_center_size(at, vec2(w + 24.0, font.size + 7.0)),
        11.0,
        alpha(Palette::INK, 0.9),
    );
    let colour = if good { Palette::LIME } else { Palette::CREAM };
    text(&ui.p, at, Align2::CENTER_CENTER, &said, font, colour);

    let button = Rect::from_center_size(egui::pos2(cx, safe.bottom() - 34.0), vec2(280.0, 52.0));
    let ready = view.seats.get(view.me as usize).is_some_and(|s| s.ready);
    let (label, can) = action(view);
    if can {
        let kind = if ready { Kind::Plain } else { Kind::Primary };
        if ui.button(button, label, kind) {
            out.push(Cmd::Ready(!ready));
        }
    } else {
        // There, but dull: the line above says why.
        let face = ui.slab(
            button,
            alpha(Palette::PANEL, 0.9),
            alpha(Palette::INK, 0.9),
            0.0,
        );
        fitted(
            &ui.p,
            face.center(),
            Align2::CENTER_CENTER,
            label,
            display(22.0),
            alpha(Palette::MUTED, 0.55),
            face.width() - 20.0,
        );
    }
    if host && !o.endless_open {
        fitted(
            &ui.p,
            egui::pos2(choice.center().x, choice.bottom() + 8.0),
            Align2::CENTER_CENTER,
            CLOSED_LINE,
            body(11.0),
            Palette::MUTED,
            choice.width(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Is {
        Ready,
        NotReady,
        Lost,
        JustJoined,
        Left,
    }
    const ALL: [Is; 5] = [Is::Ready, Is::NotReady, Is::Lost, Is::JustJoined, Is::Left];

    /// One to four people, everybody else in every state, seen by the host and by a guest.
    #[test]
    fn every_room_says_who_is_missing_and_what_to_do() {
        let base = crate::demo::view("room-4").expect("a posed view");
        for people in 1..=4usize {
            for me in 0..people.min(2) {
                for mine in [false, true] {
                    for code in 0..5usize.pow(people as u32 - 1) {
                        let mut view = crate::demo::view("room-4").expect("a posed view");
                        view.seats = base.seats[..people].to_vec();
                        view.me = me as u8;
                        let mut states = Vec::new();
                        let mut joined = None;
                        let mut c = code;
                        for (i, seat) in view.seats.iter_mut().enumerate() {
                            seat.gone = false;
                            seat.connected = true;
                            if i == me {
                                seat.ready = mine;
                                continue;
                            }
                            let is = ALL[c % 5];
                            c /= 5;
                            seat.ready = is == Is::Ready;
                            seat.connected = is != Is::Lost && is != Is::Left;
                            seat.gone = is == Is::Left;
                            if is == Is::JustJoined {
                                joined = Some(seat.guest.name.clone());
                            }
                            states.push((i, is, seat.guest.name.clone()));
                        }
                        let (line, good) = status(&view, true, joined.as_deref(), None, false);
                        let what =
                            format!("{people} people, seat {me}, {mine}, {states:?}: {line}");
                        let lost = states.iter().filter(|s| s.1 == Is::Lost).count();
                        // The host is not waited for to press Ready.
                        let unready = states
                            .iter()
                            .filter(|s| {
                                !matches!(s.1, Is::Ready | Is::Left) && (me == 0 || s.0 != 0)
                            })
                            .count();
                        let here = 1 + states.iter().filter(|s| s.1 != Is::Left).count();
                        // The button and the line never disagree.
                        let (label, can) = action(&view);
                        assert_eq!(
                            label,
                            match (mine, me) {
                                (true, _) => "Not ready after all",
                                (false, 0) => "Start",
                                _ => "I'm ready",
                            },
                            "{what}"
                        );
                        if label == "Start" {
                            assert_eq!(can, line.ends_with("Press Start"), "{what}");
                        } else {
                            assert!(can, "{what}");
                        }
                        if here == 1 {
                            assert_eq!(line, "Waiting for somebody to join", "{what}");
                        } else if lost > 0 {
                            assert!(line.contains("lost contact"), "{what}");
                            assert_eq!(line.contains("remove"), me == 0, "{what}");
                        } else if joined.is_some() {
                            assert!(line.contains("has just joined"), "{what}");
                        } else if me != 0 && !mine {
                            assert!(line.starts_with("Press “I'm ready”"), "{what}");
                        } else if unready > 0 {
                            assert!(line.starts_with("Waiting for "), "{what}");
                            assert!(line.ends_with("to press Ready"), "{what}");
                        } else {
                            assert!(line.starts_with("Everybody is ready"), "{what}");
                        }
                        assert_eq!(good, line.starts_with("Everybody is ready"), "{what}");
                        assert!(!line.contains("Left"), "{what}");
                    }
                }
            }
        }
    }
}
