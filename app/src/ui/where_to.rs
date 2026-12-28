//! Where to? The four places as pictures, the lanterns won in each and what opens the next.

use super::menus::{self, Cmd};
use super::night;
use super::*;
use crate::settings::{place_key, Save, NEEDED};
use egui::{pos2, vec2, Align2, Color32, Rect, Stroke, TextureHandle};
use sev_sim::Place;

/// The places whose models are done. Only these can be chosen.
pub const FINISHED: [Place; 2] = [Place::Fair, Place::Bath];

pub fn name(place: Place) -> &'static str {
    ["Lantern Fair", "Bathhouse", "Night Train", "Snow Bell"][place.index()]
}

/// What is special there.
pub fn special(place: Place) -> &'static str {
    [
        "Cut a stall to block the way",
        "Wet floor and thick steam",
        "Roll under the tunnel beam",
        "Deep snow and a great bell",
    ][place.index()]
}

/// Each place's key colour.
pub fn key_colour(place: Place) -> Color32 {
    [
        Color32::from_rgb(0xff, 0xb3, 0x47),
        Color32::from_rgb(0x2f, 0xc4, 0xb0),
        Color32::from_rgb(0xd8, 0x3a, 0x3a),
        Color32::from_rgb(0xa9, 0xd4, 0xff),
    ][place.index()]
}

/// Why a place cannot be chosen, if it cannot.
pub fn shut(save: &Save, place: Place) -> Option<String> {
    if !FINISHED.contains(&place) {
        return Some("Coming soon".into());
    }
    let n = NEEDED[place.index()];
    (!save.open(place)).then(|| format!("Win {n} lantern{} to open", if n == 1 { "" } else { "s" }))
}

/// A dot in the place's colour, for where there is no room for its picture.
pub fn swatch(ui: &Ui, c: egui::Pos2, r: f32, place: Place) {
    ui.p.circle_filled(c, r, key_colour(place));
    ui.p.circle_stroke(c, r, Stroke::new(2.0_f32, Palette::INK));
}

/// Small pictures of the places, rendered by the program itself (`--shot still`). The two that have no
/// model yet are drawn.
pub struct Stills([Option<TextureHandle>; 4]);

const FAIR: &[u8] = include_bytes!("../../assets/stills/fair.png");
const BATH: &[u8] = include_bytes!("../../assets/stills/bath.png");

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let size = [info.width as usize, info.height as usize];
    (info.color_type == png::ColorType::Rgba)
        .then(|| egui::ColorImage::from_rgba_unmultiplied(size, &buf[..info.buffer_size()]))
}

impl Stills {
    pub fn load(ctx: &egui::Context) -> Stills {
        let one = |name: &str, bytes: &[u8]| {
            decode(bytes).map(|i| ctx.load_texture(name, i, egui::TextureOptions::LINEAR))
        };
        Stills([one("fair", FAIR), one("bath", BATH), None, None])
    }
}

/// A shape from points given as parts of the picture.
fn shape(p: &egui::Painter, r: Rect, points: &[(f32, f32)], colour: Color32) {
    let at = |&(x, y): &(f32, f32)| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    poly(p, points.iter().map(at).collect(), colour);
}

/// The Night Train: far hills, red lacquer cars lit from inside, and the near side of the line, all under
/// a big moon.
fn train(p: &egui::Painter, r: Rect) {
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let rgb = Color32::from_rgb;
    let h = r.height();
    gradient(p, r, rgb(0x05, 0x05, 0x14), rgb(0x34, 0x2c, 0x5c));
    for k in 0..14 {
        let (x, y) = ((k * 37 % 97) as f32 / 100.0, (k * 23 % 31) as f32 / 100.0);
        p.circle_filled(
            at(x + 0.02, y + 0.03),
            h * 0.006,
            Color32::from_white_alpha(150),
        );
    }
    let moon = at(0.76, 0.22);
    glow(
        p,
        moon,
        h * 0.55,
        h * 0.55,
        Color32::from_rgba_unmultiplied(0xc8, 0xd4, 0xff, 80),
    );
    p.circle_filled(moon, h * 0.13, rgb(0xee, 0xf1, 0xff));
    p.circle_filled(
        moon + vec2(-h * 0.035, -h * 0.02),
        h * 0.03,
        rgb(0xd2, 0xd8, 0xf2),
    );
    // Far: hills, their ridges catching the light.
    shape(
        p,
        r,
        &[
            (0.0, 0.54),
            (0.18, 0.4),
            (0.34, 0.52),
            (0.52, 0.36),
            (0.72, 0.53),
            (0.88, 0.44),
            (1.0, 0.5),
            (1.0, 0.8),
            (0.0, 0.8),
        ],
        rgb(0x22, 0x1d, 0x44),
    );
    shape(
        p,
        r,
        &[
            (0.0, 0.64),
            (0.26, 0.54),
            (0.5, 0.66),
            (0.78, 0.56),
            (1.0, 0.66),
            (1.0, 0.8),
            (0.0, 0.8),
        ],
        rgb(0x15, 0x11, 0x2e),
    );
    // Middle: the cars.
    for i in 0..3 {
        let x = 0.02 + i as f32 * 0.335;
        let car = Rect::from_min_max(at(x, 0.5), at(x + 0.31, 0.75));
        p.rect_filled(car, 2.0, rgb(0x9e, 0x1f, 0x2b));
        p.rect_filled(
            Rect::from_min_max(at(x, 0.67), at(x + 0.31, 0.75)),
            0.0,
            rgb(0x66, 0x10, 0x1e),
        );
        shape(
            p,
            r,
            &[
                (x - 0.008, 0.51),
                (x + 0.03, 0.45),
                (x + 0.28, 0.45),
                (x + 0.319, 0.51),
            ],
            rgb(0x0c, 0x08, 0x14),
        );
        p.line_segment(
            [at(x + 0.03, 0.45), at(x + 0.28, 0.45)],
            Stroke::new(1.5_f32, rgb(0xb8, 0xc6, 0xf4)),
        );
        for k in 0..3 {
            let w = x + 0.035 + k as f32 * 0.09;
            p.rect_filled(
                Rect::from_min_max(at(w, 0.55), at(w + 0.06, 0.65)),
                1.5,
                rgb(0xff, 0xc4, 0x62),
            );
            p.line_segment(
                [at(w + 0.03, 0.55), at(w + 0.03, 0.65)],
                Stroke::new(1.0_f32, rgb(0x66, 0x10, 0x1e)),
            );
        }
        glow(
            p,
            at(x + 0.155, 0.8),
            r.width() * 0.16,
            h * 0.07,
            Color32::from_rgba_unmultiplied(0xff, 0xa0, 0x40, 70),
        );
        for k in [0.05, 0.11, 0.2, 0.26] {
            p.circle_filled(at(x + k, 0.77), h * 0.034, rgb(0x06, 0x04, 0x0c));
            p.circle_stroke(
                at(x + k, 0.77),
                h * 0.034,
                Stroke::new(1.0_f32, rgb(0x55, 0x58, 0x80)),
            );
        }
    }
    // Near: the embankment, the rail shining, and a signal.
    shape(
        p,
        r,
        &[(0.0, 0.8), (1.0, 0.8), (1.0, 1.0), (0.0, 1.0)],
        rgb(0x08, 0x05, 0x12),
    );
    for k in 0..12 {
        let x = k as f32 * 0.09;
        p.line_segment(
            [at(x, 0.87), at(x - 0.03, 0.95)],
            Stroke::new(2.5_f32, rgb(0x24, 0x1a, 0x30)),
        );
    }
    p.line_segment(
        [at(0.0, 0.89), at(1.0, 0.89)],
        Stroke::new(1.5_f32, rgb(0x8c, 0x98, 0xc8)),
    );
    p.line_segment(
        [at(0.08, 1.0), at(0.08, 0.3)],
        Stroke::new(r.width() * 0.016, rgb(0x04, 0x02, 0x08)),
    );
    p.line_segment(
        [at(0.04, 0.36), at(0.12, 0.36)],
        Stroke::new(2.0_f32, rgb(0x04, 0x02, 0x08)),
    );
    glow(
        p,
        at(0.08, 0.29),
        h * 0.16,
        h * 0.16,
        Color32::from_rgba_unmultiplied(0xff, 0x40, 0x30, 110),
    );
    p.circle_filled(at(0.08, 0.29), h * 0.035, rgb(0xff, 0x5a, 0x48));
}

/// The Snow Bell: blue-white heights, the bell tower among pines and drifts in front, a pink rim at the
/// horizon.
fn snow(p: &egui::Painter, r: Rect) {
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let rgb = Color32::from_rgb;
    let h = r.height();
    let sky = |a: f32, b: f32| Rect::from_min_max(at(0.0, a), at(1.0, b));
    gradient(
        p,
        sky(0.0, 0.24),
        rgb(0x1c, 0x2a, 0x58),
        rgb(0x6a, 0x7c, 0xb4),
    );
    gradient(
        p,
        sky(0.24, 0.5),
        rgb(0x6a, 0x7c, 0xb4),
        rgb(0xff, 0x93, 0xb0),
    );
    gradient(
        p,
        sky(0.5, 0.66),
        rgb(0xff, 0x93, 0xb0),
        rgb(0xff, 0xc4, 0xcc),
    );
    // Far: peaks, pale with distance, low enough to leave the pink rim showing.
    shape(
        p,
        r,
        &[(0.0, 0.62), (0.2, 0.46), (0.42, 0.62)],
        rgb(0x9a, 0xac, 0xda),
    );
    shape(
        p,
        r,
        &[(0.138, 0.51), (0.2, 0.46), (0.268, 0.51), (0.2, 0.497)],
        rgb(0xf0, 0xf5, 0xff),
    );
    shape(
        p,
        r,
        &[(0.52, 0.64), (0.8, 0.44), (1.0, 0.58), (1.0, 0.64)],
        rgb(0x86, 0x9a, 0xcc),
    );
    shape(
        p,
        r,
        &[(0.728, 0.492), (0.8, 0.44), (0.872, 0.49), (0.8, 0.475)],
        rgb(0xf0, 0xf5, 0xff),
    );
    shape(
        p,
        r,
        &[(0.0, 0.62), (1.0, 0.6), (1.0, 1.0), (0.0, 1.0)],
        rgb(0xbc, 0xcc, 0xf0),
    );
    // Middle: the tower, its roof heavy with snow, and the bell alight.
    let wood = rgb(0x3c, 0x1f, 0x2e);
    glow(
        p,
        at(0.5, 0.5),
        h * 0.5,
        h * 0.4,
        Color32::from_rgba_unmultiplied(0xff, 0xc0, 0x60, 90),
    );
    for x in [0.385, 0.615] {
        p.line_segment(
            [at(x, 0.33), at(x, 0.74)],
            Stroke::new(r.width() * 0.024, wood),
        );
    }
    p.line_segment(
        [at(0.385, 0.42), at(0.615, 0.42)],
        Stroke::new(r.width() * 0.012, wood),
    );
    shape(
        p,
        r,
        &[(0.455, 0.45), (0.545, 0.45), (0.572, 0.62), (0.428, 0.62)],
        Palette::AMBER,
    );
    shape(
        p,
        r,
        &[(0.455, 0.45), (0.482, 0.45), (0.47, 0.62), (0.428, 0.62)],
        rgb(0xff, 0xdc, 0x8c),
    );
    shape(p, r, &[(0.29, 0.37), (0.5, 0.16), (0.71, 0.37)], wood);
    shape(
        p,
        r,
        &[
            (0.29, 0.34),
            (0.5, 0.12),
            (0.71, 0.34),
            (0.66, 0.35),
            (0.5, 0.2),
            (0.34, 0.35),
        ],
        rgb(0xf6, 0xfa, 0xff),
    );
    let pine = |x: f32, foot: f32, tall: f32, green: Color32| {
        for k in 0..3 {
            let top = foot - tall + k as f32 * tall * 0.24;
            let (wide, low) = (tall * (0.11 + 0.045 * k as f32), top + tall * 0.42);
            shape(p, r, &[(x, top), (x + wide, low), (x - wide, low)], green);
            shape(
                p,
                r,
                &[
                    (x, top),
                    (x + wide * 0.4, top + tall * 0.17),
                    (x, top + tall * 0.12),
                    (x - wide * 0.4, top + tall * 0.17),
                ],
                rgb(0xe8, 0xf0, 0xff),
            );
        }
    };
    for (x, foot, tall) in [(0.24, 0.74, 0.3), (0.75, 0.73, 0.26)] {
        pine(x, foot, tall, rgb(0x34, 0x5c, 0x6c));
    }
    // Near: drifts with their own shadows, two dark pines and the snow still falling.
    shape(
        p,
        r,
        &[
            (0.0, 0.76),
            (0.28, 0.72),
            (0.55, 0.8),
            (0.8, 0.75),
            (1.0, 0.79),
            (1.0, 1.0),
            (0.0, 1.0),
        ],
        rgb(0xdc, 0xe6, 0xff),
    );
    shape(
        p,
        r,
        &[
            (0.0, 0.9),
            (0.34, 0.83),
            (0.66, 0.93),
            (1.0, 0.86),
            (1.0, 1.0),
            (0.0, 1.0),
        ],
        rgb(0xf6, 0xfa, 0xff),
    );
    pine(0.09, 0.94, 0.56, rgb(0x14, 0x2e, 0x40));
    pine(0.92, 0.9, 0.48, rgb(0x14, 0x2e, 0x40));
    for k in 0..22 {
        let (x, y) = ((k * 41 % 101) as f32 / 101.0, (k * 67 % 89) as f32 / 92.0);
        p.circle_filled(
            at(x, y + 0.02),
            h * (0.007 + (k % 3) as f32 * 0.003),
            Color32::from_white_alpha(210),
        );
    }
}

fn picture(p: &egui::Painter, rect: Rect, stills: &Stills, place: Place) {
    match &stills.0[place.index()] {
        Some(t) => {
            // Cropped to fill, never squashed.
            let size = t.size_vec2();
            let (have, want) = (size.x / size.y, rect.width() / rect.height());
            let (u, v) = if have > want {
                (want / have, 1.0)
            } else {
                (1.0, have / want)
            };
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(u, v));
            p.image(t.id(), rect, uv, Color32::WHITE);
        }
        None if place == Place::Train => train(p, rect),
        None => snow(p, rect),
    }
}

fn lock(p: &egui::Painter, c: egui::Pos2) {
    p.circle_filled(c, 21.0, alpha(Palette::INK, 0.9));
    p.circle_stroke(
        c - vec2(0.0, 5.0),
        6.5,
        Stroke::new(3.0_f32, Palette::CREAM),
    );
    p.rect_filled(
        Rect::from_center_size(c + vec2(0.0, 4.0), vec2(21.0, 15.0)),
        3.0,
        Palette::CREAM,
    );
}

/// `chosen` marks the place already picked.
pub fn where_to(ui: &mut Ui, save: &Save, stills: &Stills, chosen: Place) -> Vec<Cmd> {
    let mut out = Vec::new();
    menus::scrim(ui, 0.86);
    menus::heading(ui, "Where to?");
    if ui.back() {
        out.push(Cmd::Back);
    }
    let safe = ui.safe;
    let cx = safe.center().x;
    let gap = 10.0;
    let w = ((safe.width() - 28.0 - gap * 3.0) / 4.0).min(212.0);
    let top = safe.top() + 66.0;
    let h = (safe.bottom() - 40.0 - top).min(264.0);
    let top = top + (safe.bottom() - 40.0 - top - h) * 0.5;
    for place in Place::ALL {
        let i = place.index();
        let x = cx + (i as f32 - 2.0) * (w + gap) + gap * 0.5;
        let rect = Rect::from_min_size(pos2(x, top), vec2(w, h));
        let why = shut(save, place);
        let (click, a) = ui.touch(id_of(name(place)), rect);
        let lit = if why.is_none() { a } else { 0.0 };
        let face = ui.slab(
            rect,
            mix(Palette::PANEL, Color32::WHITE, lit * 0.15),
            Color32::from_rgb(0x10, 0x09, 0x26),
            lit,
        );
        let pic = Rect::from_min_size(
            face.min + vec2(7.0, 7.0),
            vec2(face.width() - 14.0, (h * 0.4).min((w - 14.0) * 0.8)),
        );
        picture(&ui.p, pic, stills, place);
        if why.is_some() {
            // A drawing for a place still to come is left brighter than a shut door.
            let dim = if stills.0[i].is_some() { 0.5 } else { 0.18 };
            ui.p.rect_filled(pic, 0.0, alpha(Palette::INK, dim));
            // Over a drawing it sits in the corner: the middle is what tells the places apart.
            let at = if stills.0[i].is_some() {
                pic.center()
            } else {
                pic.max - vec2(24.0, 24.0)
            };
            lock(&ui.p, at);
        }
        ui.p.rect_stroke(
            pic,
            0.0,
            Stroke::new(
                if place == chosen && why.is_none() {
                    3.0_f32
                } else {
                    1.5
                },
                if place == chosen && why.is_none() {
                    Palette::LIME
                } else {
                    key_colour(place)
                },
            ),
            egui::StrokeKind::Outside,
        );
        let wide = w - 14.0;
        let named = fitted(
            &ui.p,
            pos2(face.center().x, pic.bottom() + 8.0),
            Align2::CENTER_TOP,
            name(place),
            display(20.0),
            if why.is_none() {
                Palette::CREAM
            } else {
                Palette::MUTED
            },
            wide,
        );
        // The lanterns, or why not, sit at the foot; what is special takes the middle.
        let foot = face.bottom() - 26.0;
        let room = foot - 18.0 - named.bottom() - 2.0;
        let mut size = 13.0;
        let galley = loop {
            let mut job = egui::text::LayoutJob::simple(
                special(place).to_string(),
                body(size),
                Palette::MUTED,
                wide,
            );
            job.halign = egui::Align::Center;
            let g = ui.p.layout_job(job);
            if g.size().y <= room || size < 8.0 {
                #[cfg(test)]
                shrunk(special(place), size / 13.0);
                break g;
            }
            size -= 0.5;
        };
        ui.p.galley(
            pos2(face.center().x, named.bottom() + 2.0),
            galley,
            Palette::MUTED,
        );
        match &why {
            Some(why) => {
                stacked(
                    &ui.p,
                    pos2(face.center().x, foot),
                    why,
                    bold(13.0),
                    Palette::AMBER,
                    wide,
                );
            }
            None => {
                let bits = save.lanterns_at(place_key(place));
                for k in 0..3 {
                    let c = pos2(face.center().x + (k as f32 - 1.0) * 30.0, foot);
                    night::lantern(&ui.p, c, 12.0, bits & (1 << k) != 0);
                }
            }
        }
        if click && why.is_none() {
            out.push(Cmd::ChoosePlace(place));
        }
    }
    fitted(
        &ui.p,
        pos2(cx, safe.bottom() - 18.0),
        Align2::CENTER_CENTER,
        &format!("{} of 12 lanterns", save.lantern_count()),
        bold(14.0),
        Palette::CREAM,
        safe.width() - 40.0,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stills_are_small_and_readable() {
        for bytes in [FAIR, BATH] {
            assert!(bytes.len() <= 80 * 1024, "{}", bytes.len());
            let img = decode(bytes).expect("a picture");
            assert!(img.size[0] >= 320);
        }
    }

    #[test]
    fn a_place_needs_both_its_model_and_its_lanterns() {
        let mut save = Save::default();
        assert_eq!(shut(&save, Place::Fair), None);
        assert_eq!(
            shut(&save, Place::Bath).as_deref(),
            Some("Win 1 lantern to open")
        );
        for p in Place::ALL {
            save.record_night(place_key(p), 7, 0);
        }
        assert_eq!(shut(&save, Place::Bath), None);
        assert_eq!(shut(&save, Place::Train).as_deref(), Some("Coming soon"));
        assert_eq!(shut(&save, Place::Snow).as_deref(), Some("Coming soon"));
    }
}
