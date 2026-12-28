//! The Try-out's own first screen. It is an app of its own beside the normal game: one player, the fair, and nothing to choose.

use super::menus::Cmd;
use super::*;
use crate::settings::Best;
use crate::text;
use egui::{vec2, Align2, Color32, Rect};

/// Its name on the phone, in the window and in the settings.
pub const NAME: &str = "Severending Try-out";

/// What is new, in twenty-five words at most.
pub const NEW: &str = "Sprinter legs charge crooked and bounce off walls. The line on the floor shows where. Cut a pair, and each leg goes on alone.";

/// Whether the Try-out has any use for a command. Rooms, radios, places and nights are the normal game's.
pub fn has(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Settings
            | Cmd::Credits
            | Cmd::Licences
            | Cmd::Back
            | Cmd::StartPractice
            | Cmd::Resume
            | Cmd::PlayAgain
            | Cmd::Leave
            | Cmd::Changed
    )
}

pub fn first_screen(ui: &mut Ui, best: Best, version: &str) -> Vec<Cmd> {
    let mut out = Vec::new();
    let (s, safe) = (ui.screen, ui.safe);
    gradient(
        &ui.p,
        Rect::from_min_max(egui::pos2(s.left(), s.top() + s.height() * 0.3), s.max),
        Color32::TRANSPARENT,
        alpha(Palette::INK, 0.94),
    );
    vignette(&ui.p, s, s.height() * 0.3, Color32::from_black_alpha(110));
    let cx = safe.center().x;
    let size = (safe.width() * 0.080).min(74.0);
    let y = safe.top() + safe.height() * 0.24;
    let reveal = (ui.enter * 0.8).min(1.0);
    logo(&ui.p, egui::pos2(cx, y), size, reveal, ui.time);
    let name = title(
        &ui.p,
        egui::pos2(cx, y + size * 0.62),
        Align2::CENTER_TOP,
        "Try-out",
        34.0,
        Palette::AMBER,
    );
    // Somebody is always wandering about behind these words.
    let wide = (safe.width() - 60.0).min(540.0);
    let what =
        ui.p.layout(NEW.to_string(), body(15.0), Palette::CREAM, wide);
    let top = name.bottom() + 1.0;
    let high = 17.0 * text_scale() * 1.4 + 8.0 + what.size().y;
    ui.p.rect_filled(
        Rect::from_min_max(
            egui::pos2(cx - wide * 0.5 - 14.0, top - 3.0),
            egui::pos2(cx + wide * 0.5 + 14.0, top + high + 8.0),
        ),
        14.0,
        alpha(Palette::INK, 0.62),
    );
    let one = title(
        &ui.p,
        egui::pos2(cx, top),
        Align2::CENTER_TOP,
        "For one player",
        17.0,
        Palette::CREAM,
    );
    paragraph(
        &ui.p,
        egui::pos2(cx, one.bottom() + 8.0),
        wide,
        NEW,
        body(15.0),
        Palette::CREAM,
    );

    let y = safe.bottom() - 50.0 + (1.0 - ease_out(ui.enter)) * 30.0;
    let play = Rect::from_center_size(egui::pos2(cx, y - 4.0), vec2(230.0, 58.0));
    if ui.button(play, "Play", Kind::Primary) {
        out.push(Cmd::StartPractice);
    }
    let side = ((safe.width() - 230.0) / 2.0 - 24.0).min(150.0);
    let from = 115.0 + 10.0 + side * 0.5;
    for (at, name, cmd) in [
        (cx - from, "Settings", Cmd::Settings),
        (cx + from, "Credits", Cmd::Credits),
    ] {
        let r = Rect::from_center_size(egui::pos2(at, y), vec2(side, 50.0));
        if ui.button(r, name, Kind::Plain) {
            out.push(cmd);
        }
    }
    if best != Best::default() {
        title(
            &ui.p,
            safe.min + vec2(24.0, 14.0),
            Align2::LEFT_TOP,
            &format!("Best {} · {}", text::clock(best.time), best.score),
            15.0,
            Palette::CREAM,
        );
    }
    text(
        &ui.p,
        egui::pos2(safe.right() - 26.0, safe.top() + 14.0),
        Align2::RIGHT_TOP,
        version,
        body(10.0),
        alpha(Palette::MUTED, 0.7),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_new_is_soon_read() {
        assert!(NEW.split_whitespace().count() <= 25);
    }
}
