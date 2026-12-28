//! A small painted widget kit over `egui`'s painter. No stock egui widgets are used: every control is drawn
//! here and hit-tested against the app's own pointers, so it behaves the same on glass, mouse and in shots.

pub mod captions;
pub mod credits;
pub mod crest;
pub mod hud;
pub mod menus;
pub mod night;
pub mod room;
pub mod tip;
pub mod tryout;
pub mod where_to;

use egui::epaint::{Mesh, Shape, Vertex};
use egui::{
    pos2, vec2, Align2, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Painter,
    Pos2, Rect, Stroke, Vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

pub struct Palette;
impl Palette {
    pub const INK: Color32 = Color32::from_rgb(0x17, 0x10, 0x2e);
    pub const PANEL: Color32 = Color32::from_rgb(0x25, 0x1b, 0x45);
    pub const PANEL_HI: Color32 = Color32::from_rgb(0x35, 0x28, 0x60);
    pub const LINE: Color32 = Color32::from_rgb(0x55, 0x44, 0x8a);
    pub const CREAM: Color32 = Color32::from_rgb(0xf8, 0xf0, 0xdc);
    pub const MUTED: Color32 = Color32::from_rgb(0xb4, 0xa8, 0xd4);
    pub const LIME: Color32 = Color32::from_rgb(0xa8, 0xf0, 0x4a);
    pub const VERMILION: Color32 = Color32::from_rgb(0xff, 0x5a, 0x3c);
    pub const TURQUOISE: Color32 = Color32::from_rgb(0x2f, 0xd9, 0xc8);
    pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xb3, 0x47);
    pub const BLADE: Color32 = Color32::from_rgb(0xe8, 0xfb, 0xff);
    pub const SUNFLOWER: Color32 = Color32::from_rgb(0xff, 0xd1, 0x29);
    pub const VIOLET: Color32 = Color32::from_rgb(0xbd, 0x85, 0xff);
}

/// The samurai colour of a seat.
pub fn seat_colour(seat: usize) -> Color32 {
    [
        Palette::VERMILION,
        Palette::TURQUOISE,
        Palette::SUNFLOWER,
        Palette::VIOLET,
    ][seat % 4]
}

thread_local! {
    static TEXT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The player's text size, for every font asked for from here on. Set once a frame.
pub fn set_text_scale(k: f32) {
    TEXT_SCALE.set(k);
}

pub fn text_scale() -> f32 {
    TEXT_SCALE.get()
}

static LILITA: &[u8] = include_bytes!("../../assets/fonts/lilita-one/LilitaOne-Regular.ttf");
static EXO2: &[u8] = include_bytes!("../../assets/fonts/exo2/Exo2-VariableFont_wght.ttf");

pub fn install_fonts(ctx: &Context) {
    let weighted = |w: f32| {
        let tweak = egui::FontTweak {
            coords: egui::epaint::text::VariationCoords::new([(b"wght", w)]),
            ..Default::default()
        };
        Arc::new(FontData::from_static(EXO2).tweak(tweak))
    };
    let mut f = FontDefinitions::default();
    f.font_data
        .insert("lilita".into(), Arc::new(FontData::from_static(LILITA)));
    f.font_data.insert("exo".into(), weighted(520.0));
    f.font_data.insert("exo-bold".into(), weighted(750.0));
    let fallback = f.families[&FontFamily::Proportional].clone();
    for (family, first) in [("display", "lilita"), ("body", "exo"), ("bold", "exo-bold")] {
        let mut list = vec![first.to_string()];
        list.extend(fallback.iter().cloned());
        f.families.insert(FontFamily::Name(family.into()), list);
    }
    ctx.set_fonts(f);
}

pub fn display(size: f32) -> FontId {
    FontId::new(size * text_scale(), FontFamily::Name("display".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size * text_scale(), FontFamily::Name("body".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size * text_scale(), FontFamily::Name("bold".into()))
}

pub fn width_of(p: &Painter, s: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
}

#[cfg(test)]
thread_local! {
    /// What was asked to be smaller than it wanted: the words, and how much of their size they kept.
    pub static SHRUNK: std::cell::RefCell<Vec<(String, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub fn shrunk(s: &str, kept: f32) {
    SHRUNK.with_borrow_mut(|v| v.push((s.to_string(), kept)));
}

/// The font made small enough for `s` to be no wider than `width`: nothing is ever cut off.
pub fn fit(p: &Painter, s: &str, mut font: FontId, width: f32) -> FontId {
    let w = width_of(p, s, &font);
    #[cfg(test)]
    let wanted = font.size;
    if w > width {
        font.size *= width / w;
        while font.size > 6.0 && width_of(p, s, &font) > width {
            font.size -= 0.25;
        }
    }
    #[cfg(test)]
    shrunk(s, font.size / wanted);
    font
}

/// Words centred on `centre` with a shadow, on two lines if one will not hold them at this size.
pub fn stacked(
    p: &Painter,
    centre: Pos2,
    s: &str,
    mut font: FontId,
    colour: Color32,
    width: f32,
) -> Rect {
    let words = if width_of(p, s, &font) > width {
        split(s)
    } else {
        s.to_string()
    };
    let longest = words
        .lines()
        .max_by(|a, b| width_of(p, a, &font).total_cmp(&width_of(p, b, &font)));
    font = fit(p, longest.unwrap_or(s), font, width);
    let galley = |colour| {
        let mut job =
            egui::text::LayoutJob::simple(words.clone(), font.clone(), colour, f32::INFINITY);
        job.halign = egui::Align::Center;
        p.layout_job(job)
    };
    let face = galley(colour);
    let top = pos2(centre.x, centre.y - face.size().y * 0.5);
    let shade = Color32::from_black_alpha(150);
    p.galley(top + vec2(0.0, font.size * 0.09), galley(shade), shade);
    let rect = face.rect.translate(top.to_vec2());
    p.galley(top, face, colour);
    rect
}

/// Broken at the space nearest the middle.
pub fn split(s: &str) -> String {
    let middle = s.len() / 2;
    match s.match_indices(' ').min_by_key(|(i, _)| i.abs_diff(middle)) {
        Some((i, _)) => format!("{}\n{}", &s[..i], &s[i + 1..]),
        None => s.to_string(),
    }
}

/// One line, shrunk if it must be.
pub fn fitted(
    p: &Painter,
    at: Pos2,
    align: Align2,
    s: &str,
    font: FontId,
    colour: Color32,
    width: f32,
) -> Rect {
    let font = fit(p, s, font, width);
    p.text(at, align, s, font, colour)
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, a0] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a0 as f32 * a.clamp(0.0, 1.0)) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_premultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

pub fn ease_out(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

pub fn poly(p: &Painter, points: Vec<Pos2>, fill: Color32) {
    p.add(Shape::convex_polygon(points, fill, Stroke::NONE));
}

/// A rectangle with its corners rounded by `r`, except top-right and bottom-left which are sliced off:
/// the house shape, after a blade cut.
pub fn cut_shape(rect: Rect, r: f32, cut: f32) -> Vec<Pos2> {
    let mut v = Vec::with_capacity(24);
    let corner = |v: &mut Vec<Pos2>, c: Pos2, from: f32| {
        for i in 0..=5 {
            let a = from + i as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            v.push(c + vec2(a.cos(), a.sin()) * r);
        }
    };
    use std::f32::consts::{FRAC_PI_2, PI};
    corner(&mut v, rect.left_top() + vec2(r, r), PI);
    v.push(pos2(rect.right() - cut, rect.top()));
    v.push(pos2(rect.right(), rect.top() + cut));
    corner(&mut v, rect.right_bottom() - vec2(r, r), 0.0);
    v.push(pos2(rect.left() + cut, rect.bottom()));
    v.push(pos2(rect.left(), rect.bottom() - cut));
    let _ = FRAC_PI_2;
    v
}

/// A vertical gradient over a rectangle.
pub fn gradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    for (pos, c) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        m.vertices.push(Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color: c,
        });
    }
    m.indices = vec![0, 1, 2, 0, 2, 3];
    p.add(Shape::mesh(m));
}

/// Glow that fades from `colour` in the middle to nothing.
pub fn glow(p: &Painter, c: Pos2, rx: f32, ry: f32, colour: Color32) {
    const N: u32 = 40;
    let mut m = Mesh::default();
    m.vertices.push(Vertex {
        pos: c,
        uv: egui::epaint::WHITE_UV,
        color: colour,
    });
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        m.vertices.push(Vertex {
            pos: c + vec2(a.cos() * rx, a.sin() * ry),
            uv: egui::epaint::WHITE_UV,
            color: Color32::TRANSPARENT,
        });
        m.indices.extend([0, 1 + i, 1 + (i + 1) % N]);
    }
    p.add(Shape::mesh(m));
}

/// Darken (or tint) the screen edges.
pub fn vignette(p: &Painter, screen: Rect, depth: f32, colour: Color32) {
    let inner = screen.shrink(depth);
    let outer = [
        screen.left_top(),
        screen.right_top(),
        screen.right_bottom(),
        screen.left_bottom(),
    ];
    let ins = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
    ];
    let mut m = Mesh::default();
    for i in 0..4 {
        m.vertices.push(Vertex {
            pos: outer[i],
            uv: egui::epaint::WHITE_UV,
            color: colour,
        });
        m.vertices.push(Vertex {
            pos: ins[i],
            uv: egui::epaint::WHITE_UV,
            color: Color32::TRANSPARENT,
        });
    }
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        m.indices
            .extend([i * 2, j * 2, j * 2 + 1, i * 2, j * 2 + 1, i * 2 + 1]);
    }
    p.add(Shape::mesh(m));
}

pub fn text(p: &Painter, at: Pos2, align: Align2, s: &str, font: FontId, colour: Color32) -> Rect {
    p.text(at, align, s, font, colour)
}

/// Display lettering with a drop shadow, legible over a busy 3D scene.
pub fn title(p: &Painter, at: Pos2, align: Align2, s: &str, size: f32, colour: Color32) -> Rect {
    p.text(
        at + vec2(0.0, size * 0.09),
        align,
        s,
        display(size),
        Color32::from_black_alpha(150),
    );
    p.text(at, align, s, display(size), colour)
}

/// Wrapped, centred body copy. Returns its height.
pub fn paragraph(
    p: &Painter,
    centre_top: Pos2,
    width: f32,
    s: &str,
    font: FontId,
    colour: Color32,
) -> f32 {
    let mut job = egui::text::LayoutJob::simple(s.to_string(), font, colour, width);
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let h = galley.size().y;
    p.galley(centre_top, galley, colour);
    h
}

#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub id: u64,
    pub start: Pos2,
    pub pos: Pos2,
    pub down_at: f64,
    pub released: bool,
    /// Already used (a long press fired, or a screen changed under it).
    pub spent: bool,
}

/// What screens need to draw and to feel touches.
#[derive(Default)]
pub struct Input {
    pub pointers: Vec<Pointer>,
    /// Every button of the last frame that was wholly in view.
    pub hits: Vec<Rect>,
    /// Press animation by widget id.
    anim: HashMap<u64, f32>,
}

impl Input {
    pub fn down(&mut self, id: u64, pos: Pos2, now: f64) {
        self.pointers.retain(|p| p.id != id);
        self.pointers.push(Pointer {
            id,
            start: pos,
            pos,
            down_at: now,
            released: false,
            spent: false,
        });
    }
    pub fn moved(&mut self, id: u64, pos: Pos2) {
        if let Some(p) = self.pointers.iter_mut().find(|p| p.id == id && !p.released) {
            p.pos = pos;
        }
    }
    pub fn up(&mut self, id: u64, pos: Pos2) {
        if let Some(p) = self.pointers.iter_mut().find(|p| p.id == id && !p.released) {
            p.pos = pos;
            p.released = true;
        }
    }
    pub fn cancel(&mut self, id: u64) {
        self.pointers.retain(|p| p.id != id);
    }
    pub fn end_frame(&mut self) {
        self.pointers.retain(|p| !p.released);
    }
    /// Fingers already down must not press anything on the next screen.
    pub fn spend_all(&mut self) {
        for p in &mut self.pointers {
            p.spent = true;
        }
    }
}

pub struct Ui<'a> {
    pub p: Painter,
    pub input: &'a mut Input,
    pub screen: Rect,
    /// The screen minus cutouts.
    pub safe: Rect,
    pub time: f64,
    pub dt: f32,
    /// 0 to 1 since this screen appeared.
    pub enter: f32,
    /// A control was pressed this frame.
    pub clicked: bool,
    /// Inside a scrolling list: only what shows can be pressed, and a drag presses nothing.
    pub clip: Option<Rect>,
}

/// How far a finger may wander before it is scrolling rather than pressing.
const DRAG: f32 = 12.0;

/// A list dragged by the thumb, which runs on a little when let go.
#[derive(Default)]
pub struct Scroll {
    at: f32,
    /// The furthest it can go, as last laid out.
    pub most: f32,
    speed: f32,
    /// The finger holding it: which, where the list was, and where the finger was a frame ago.
    held: Option<(u64, f32, f32)>,
}

impl Scroll {
    pub fn offset(&self) -> f32 {
        self.at
    }

    /// Where the list is now, following a held finger.
    pub fn follow(&mut self, ui: &Ui, area: Rect) -> f32 {
        let dt = ui.dt.max(1.0 / 240.0);
        let finger = ui
            .input
            .pointers
            .iter()
            .find(|q| !q.spent && area.contains(q.start));
        match finger {
            Some(q) => {
                let (from, last) = match self.held {
                    Some((id, from, last)) if id == q.id => (from, last),
                    _ => (self.at, q.start.y),
                };
                self.at = (from + q.start.y - q.pos.y).clamp(0.0, self.most);
                let now = (last - q.pos.y) / dt;
                self.speed += (now - self.speed) * 0.5;
                self.held = (!q.released).then_some((q.id, from, q.pos.y));
            }
            None => {
                self.held = None;
                self.at += self.speed * dt;
                self.speed *= (-4.0 * dt).exp();
                if self.speed.abs() < 8.0 || self.at <= 0.0 || self.at >= self.most {
                    self.speed = 0.0;
                }
            }
        }
        self.at = self.at.clamp(0.0, self.most);
        self.at
    }

    /// A bar on the right showing there is more.
    pub fn bar(&self, ui: &Ui, area: Rect) {
        if self.most > 0.5 {
            let track = area.height() - 16.0;
            let len = (track * area.height() / (area.height() + self.most)).max(36.0);
            let top = area.top() + 8.0 + (track - len) * self.at / self.most;
            ui.p.rect_filled(
                Rect::from_min_size(pos2(area.right() - 6.0, top), vec2(5.0, len)),
                2.5,
                alpha(Color32::WHITE, 0.35),
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Plain,
    Quiet,
}

pub fn id_of(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

impl Ui<'_> {
    /// Press state and click for an area. The animation value is 0 idle to 1 held.
    pub fn touch(&mut self, id: u64, rect: Rect) -> (bool, f32) {
        let mut held = false;
        let mut click = false;
        if self.clip.is_none_or(|c| c.expand(0.5).contains_rect(rect)) {
            self.input.hits.push(rect);
        }
        for q in &mut self.input.pointers {
            if q.spent || !rect.contains(q.start) || !rect.contains(q.pos) {
                continue;
            }
            if let Some(c) = self.clip {
                if !c.contains(q.start) || (q.pos.y - q.start.y).abs() > DRAG {
                    continue;
                }
            }
            if q.released {
                click = true;
                q.spent = true;
            } else {
                held = true;
            }
        }
        let a = self.input.anim.entry(id).or_insert(0.0);
        let target = if held || click { 1.0 } else { 0.0 };
        *a += (target - *a) * (1.0 - (-self.dt * if target > *a { 40.0 } else { 14.0 }).exp());
        if click {
            *a = 1.0;
            self.clicked = true;
        }
        (click, *a)
    }

    /// True once when the area has been held still for `secs`.
    pub fn long_press(&mut self, rect: Rect, secs: f64) -> bool {
        for q in &mut self.input.pointers {
            if !q.spent
                && !q.released
                && rect.contains(q.start)
                && rect.contains(q.pos)
                && self.time - q.down_at >= secs
            {
                q.spent = true;
                return true;
            }
        }
        false
    }

    /// The raised slab behind a button; returns where its face ended up.
    pub fn slab(&self, rect: Rect, face: Color32, edge: Color32, press: f32) -> Rect {
        let depth = 5.0;
        let r = (rect.height() * 0.22).min(14.0);
        let cut = (rect.height() * 0.28).min(20.0);
        poly(
            &self.p,
            cut_shape(rect.translate(vec2(0.0, depth + 3.0)), r, cut),
            Color32::from_black_alpha(70),
        );
        poly(
            &self.p,
            cut_shape(rect.translate(vec2(0.0, depth)), r, cut),
            edge,
        );
        let top = rect.translate(vec2(0.0, depth * press)).shrink(press * 0.8);
        poly(&self.p, cut_shape(top, r, cut), face);
        // A lit upper lip.
        self.p.line_segment(
            [
                top.left_top() + vec2(r, 2.0),
                top.right_top() + vec2(-cut - 1.0, 2.0),
            ],
            Stroke::new(2.0_f32, alpha(Color32::WHITE, 0.28)),
        );
        top
    }

    pub fn button(&mut self, rect: Rect, label: &str, kind: Kind) -> bool {
        let (click, a) = self.touch(id_of(label), rect);
        let (face, edge, ink) = match kind {
            Kind::Primary => (
                Palette::LIME,
                Color32::from_rgb(0x55, 0x8f, 0x1c),
                Palette::INK,
            ),
            Kind::Plain => (
                Palette::PANEL_HI,
                Color32::from_rgb(0x17, 0x0f, 0x33),
                Palette::CREAM,
            ),
            Kind::Quiet => (
                alpha(Palette::INK, 0.82),
                Color32::from_rgb(0x0c, 0x07, 0x1c),
                Palette::MUTED,
            ),
        };
        let top = self.slab(rect, mix(face, Color32::WHITE, a * 0.18), edge, a);
        let size = (rect.height() * 0.44).min(28.0);
        let mut font = display(size);
        font.size = font.size.min(rect.height() * 0.62);
        fitted(
            &self.p,
            top.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            ink,
            rect.width() - 18.0,
        );
        click
    }

    /// A panel that rises into place as the screen appears.
    pub fn panel(&self, rect: Rect) -> Rect {
        let rect = rect.translate(vec2(0.0, (1.0 - ease_out(self.enter)) * 18.0));
        let r = 18.0;
        poly(
            &self.p,
            cut_shape(rect.expand(1.0).translate(vec2(0.0, 6.0)), r, 30.0),
            Color32::from_black_alpha(90),
        );
        poly(
            &self.p,
            cut_shape(rect.expand(1.5), r, 30.0),
            alpha(Palette::LINE, 0.9),
        );
        poly(
            &self.p,
            cut_shape(rect, r, 29.0),
            alpha(Palette::PANEL, 0.95),
        );
        rect
    }

    /// Back arrow, top left.
    pub fn back(&mut self) -> bool {
        let rect = Rect::from_min_size(self.safe.min + vec2(14.0, 12.0), vec2(56.0, 48.0));
        let (click, a) = self.touch(id_of("back"), rect);
        let top = self.slab(
            rect,
            mix(Palette::PANEL_HI, Color32::WHITE, a * 0.2),
            Palette::INK,
            a,
        );
        let c = top.center();
        let s = Stroke::new(4.5_f32, Palette::CREAM);
        self.p
            .line_segment([c + vec2(10.0, 0.0), c + vec2(-9.0, 0.0)], s);
        self.p.line(
            vec![
                c + vec2(-1.0, -9.0),
                c + vec2(-10.0, 0.0),
                c + vec2(-1.0, 9.0),
            ],
            s,
        );
        click
    }

    pub fn toggle(&mut self, rect: Rect, id: &str, on: bool) -> bool {
        let (click, a) = self.touch(id_of(id), rect);
        let t = self
            .input
            .anim
            .entry(id_of(id) ^ 1)
            .or_insert(if on { 1.0 } else { 0.0 });
        *t += ((on as u8 as f32) - *t) * (1.0 - (-self.dt * 18.0).exp());
        let t = *t;
        let track =
            Rect::from_center_size(pos2(rect.right() - 30.0, rect.center().y), vec2(56.0, 30.0));
        self.p.rect_filled(
            track,
            15.0,
            mix(Palette::INK, Color32::from_rgb(0x4f, 0x86, 0x1e), t),
        );
        self.p.rect_stroke(
            track,
            15.0,
            Stroke::new(1.5_f32, mix(Palette::LINE, Palette::LIME, t)),
            egui::StrokeKind::Inside,
        );
        let knob = pos2(track.left() + 15.0 + 26.0 * t, track.center().y);
        self.p.circle_filled(
            knob + vec2(0.0, 1.5),
            12.0 + a * 2.0,
            Color32::from_black_alpha(80),
        );
        self.p
            .circle_filled(knob, 12.0 + a * 2.0, mix(Palette::MUTED, Palette::CREAM, t));
        click
    }

    /// A row of choices; returns the one pressed.
    pub fn segmented(
        &mut self,
        rect: Rect,
        id: &str,
        labels: &[&str],
        chosen: usize,
    ) -> Option<usize> {
        self.p.rect_filled(rect, 12.0, Palette::INK);
        let w = rect.width() / labels.len() as f32;
        let mut hit = None;
        for (i, label) in labels.iter().enumerate() {
            let cell =
                Rect::from_min_size(rect.min + vec2(w * i as f32, 0.0), vec2(w, rect.height()));
            let tall = ((48.0 - cell.height()) / 2.0).max(0.0);
            let (click, a) = self.touch(id_of(id) ^ (i as u64 + 2), cell.expand2(vec2(0.0, tall)));
            if click {
                hit = Some(i);
            }
            let inner = cell.shrink(3.0 + a);
            if i == chosen {
                self.p.rect_filled(inner, 9.0, Palette::LIME);
            } else if a > 0.05 {
                self.p.rect_filled(inner, 9.0, alpha(Palette::PANEL_HI, a));
            }
            let ink = if i == chosen {
                Palette::INK
            } else {
                Palette::MUTED
            };
            fitted(
                &self.p,
                cell.center(),
                Align2::CENTER_CENTER,
                label,
                bold(14.0),
                ink,
                cell.width() - 10.0,
            );
        }
        hit
    }

    /// A draggable level from 0 to 1.
    pub fn slider(&mut self, rect: Rect, value: f32) -> Option<f32> {
        let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 26.0, 8.0));
        let mut out = None;
        if self.clip.is_none_or(|c| c.expand(0.5).contains_rect(rect)) {
            self.input.hits.push(rect);
        }
        for q in &self.input.pointers {
            // In a list, a finger going up or down is scrolling it.
            let scrolling = self.clip.is_some_and(|c| {
                !c.contains(q.start) || (q.pos.y - q.start.y).abs() > (q.pos.x - q.start.x).abs()
            });
            if !q.spent && !scrolling && rect.contains(q.start) {
                out = Some(((q.pos.x - track.left()) / track.width()).clamp(0.0, 1.0));
            }
        }
        let v = out.unwrap_or(value);
        self.p.rect_filled(track, 4.0, Palette::INK);
        let mut fill = track;
        fill.set_width(track.width() * v);
        self.p.rect_filled(fill, 4.0, Palette::LIME);
        let knob = pos2(track.left() + track.width() * v, track.center().y);
        self.p
            .circle_filled(knob + vec2(0.0, 1.5), 12.0, Color32::from_black_alpha(80));
        self.p.circle_filled(knob, 12.0, Palette::CREAM);
        out
    }
}

/// Draw the game's name: two halves parted along a diagonal blade cut.
pub fn logo(p: &Painter, centre: Pos2, size: f32, reveal: f32, time: f64) {
    let font = FontId::new(size, FontFamily::Name("display".into()));
    let galley = p.layout_no_wrap("SEVERENDING".to_string(), font, Color32::WHITE);
    let tex = p.ctx().fonts(|f| f.font_image_size());
    let origin = centre - galley.size() * 0.5;
    let k = ease_out(reveal);
    // The cut: a line through the middle, rising to the right.
    let dir = vec2(1.0, -0.085).normalized();
    let normal = vec2(dir.y, -dir.x); // points up
    let offset = dir * (size * 0.075 * k) + normal * (size * 0.035 * k);
    let mut tris: Vec<[Vertex; 3]> = Vec::new();
    for row in &galley.rows {
        let m = &row.visuals.mesh;
        for t in m.indices.chunks(3) {
            let v = |i: u32| {
                let v = m.vertices[i as usize];
                Vertex {
                    pos: origin + row.pos.to_vec2() + v.pos.to_vec2(),
                    uv: pos2(v.uv.x / tex[0] as f32, v.uv.y / tex[1] as f32),
                    color: v.color,
                }
            };
            tris.push([v(t[0]), v(t[1]), v(t[2])]);
        }
    }
    // Keep the part of each triangle on one side of the cut.
    let clip = |tri: &[Vertex; 3], side: f32| -> Vec<Vertex> {
        let d = |v: &Vertex| (v.pos - centre).dot(normal) * side - size * 0.006;
        let mut out = Vec::new();
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            let (da, db) = (d(&a), d(&b));
            if da >= 0.0 {
                out.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let u = da / (da - db);
                out.push(Vertex {
                    pos: a.pos.lerp(b.pos, u),
                    uv: a.uv.lerp(b.uv, u),
                    color: a.color,
                });
            }
        }
        out
    };
    let half = |side: f32, shift: Vec2, paint: &dyn Fn(f32) -> Color32| {
        let mut mesh = Mesh::with_texture(egui::TextureId::default());
        for tri in &tris {
            let pts = clip(tri, side);
            let base = mesh.vertices.len() as u32;
            for v in &pts {
                let h = ((v.pos.y - origin.y) / galley.size().y).clamp(0.0, 1.0);
                mesh.vertices.push(Vertex {
                    pos: v.pos + shift,
                    uv: v.uv,
                    color: paint(h),
                });
            }
            for i in 2..pts.len() as u32 {
                mesh.indices.extend([base, base + i - 1, base + i]);
            }
        }
        p.add(Shape::mesh(mesh));
    };
    glow(
        p,
        centre,
        size * 4.6,
        size * 1.1,
        alpha(Color32::from_rgb(0x10, 0x08, 0x24), 0.85),
    );
    for (side, shift) in [(1.0, offset), (-1.0, -offset)] {
        // Outline, then drop, then face.
        let ink = Color32::from_rgb(0x1a, 0x0d, 0x33);
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            half(side, shift + vec2(a.cos(), a.sin()) * size * 0.055, &|_| {
                ink
            });
        }
        half(side, shift + vec2(0.0, size * 0.13), &|_| ink);
        half(side, shift + vec2(0.0, size * 0.065), &|_| {
            Color32::from_rgb(0x8c, 0x22, 0x3a)
        });
        if side > 0.0 {
            half(side, shift, &|h| {
                mix(Color32::WHITE, Color32::from_rgb(0xff, 0xe2, 0xa0), h * 1.8)
            });
        } else {
            half(side, shift, &|h| {
                mix(
                    Color32::from_rgb(0xff, 0xb3, 0x47),
                    Color32::from_rgb(0xff, 0x4a, 0x3a),
                    h * 2.0 - 0.9,
                )
            });
        }
    }
    // The blade itself: a pale sliver that shimmers.
    let len = galley.size().x * 0.62 * k;
    let w = size * 0.028;
    let flash = 0.75 + 0.25 * (time * 2.3).sin() as f32;
    let (a, b) = (centre - dir * len, centre + dir * len);
    glow(
        p,
        centre,
        len,
        size * 0.12,
        alpha(Palette::TURQUOISE, 0.35 * flash * k),
    );
    poly(
        p,
        vec![a, centre - normal * w, b, centre + normal * w],
        alpha(Palette::BLADE, k),
    );
}
