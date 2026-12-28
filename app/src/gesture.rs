//! Two-thumb touch recognition, pure and in millimetres: no window types, no clock of its own.
//!
//! Screen coordinates: x to the right, y **down**. A finger belongs to the half it lands in until it lifts.
//! The movement half is a floating analogue stick; the action half turns strokes into [`Action`]s whose
//! left and right are what the player sees (see `control` for the mapping into the world).

use glam::Vec2;
use sev_sim::{Action, Swing};

/// Fraction of the stick radius that reads as no movement.
pub const DEADZONE: f32 = 0.08;
/// Strokes that never get this far from where they started are taps or grip adjustments.
pub const TAP_MM: f32 = 4.0;
/// Half-angle of the jump and roll cones around vertical.
pub const VERTICAL_CONE: f32 = 18.0;
/// Horizontal strokes are those within this many degrees of level; the rest are diagonals.
pub const LEVEL_BAND: f32 = 22.5;
/// A straight, fast stroke resolves once it has travelled this far.
pub const INSTANT_MM: f32 = 14.0;
const INSTANT_SPEED: f32 = 110.0;
/// Accumulated turn that makes a spin while the finger is still down, and on release.
const SPIN_LIVE: f32 = 292.0;
const SPIN_RELEASE: f32 = 282.0;
/// A stroke that turned further than this but did not make a spin is a failed circle: no slash.
const FAILED_CIRCLE: f32 = 236.0;
const STEP_MM: f32 = 1.5;
const MAX_STROKES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Width of the whole screen; the split is at half of it.
    pub width_mm: f32,
    /// Movement on the right and action on the left.
    pub swap_hands: bool,
    /// Full deflection of the stick.
    pub stick_radius_mm: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            width_mm: 145.0,
            swap_hands: false,
            stick_radius_mm: 11.0,
        }
    }
}

impl Layout {
    pub fn is_movement(&self, x_mm: f32) -> bool {
        (x_mm < self.width_mm * 0.5) != self.swap_hands
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stick {
    pub origin: Vec2,
    pub thumb: Vec2,
    /// Screen-space direction (y down), length 0 to 1 after the deadzone.
    pub value: Vec2,
}

/// What the HUD needs to draw a stroke.
#[derive(Clone, Debug)]
pub struct StrokeView<'a> {
    pub points: &'a [(Vec2, f32)],
    /// What this stroke would do if lifted now (or did).
    pub predicted: Option<Action>,
    pub resolved: bool,
}

struct Stroke {
    id: u64,
    points: Vec<(Vec2, f32)>,
    /// Path resampled at [`STEP_MM`], for turn and centre.
    even: Vec<Vec2>,
    turn: f32,
    moving_since: Option<f32>,
    extent: f32,
    farthest: Vec2,
    /// Once set, the rest of the stroke is swallowed.
    emitted: Option<Action>,
}

impl Stroke {
    fn new(id: u64, p: Vec2, t: f32) -> Stroke {
        Stroke {
            id,
            points: vec![(p, t)],
            even: vec![p],
            turn: 0.0,
            moving_since: None,
            extent: 0.0,
            farthest: p,
            emitted: None,
        }
    }

    fn start(&self) -> Vec2 {
        self.points[0].0
    }

    fn push(&mut self, p: Vec2, t: f32) {
        let start = self.start();
        if self.points.len() >= 512 {
            self.points.remove(1);
        }
        self.points.push((p, t));
        let d = p.distance(start);
        if d > self.extent {
            self.extent = d;
            self.farthest = p;
        }
        if d > 1.5 && self.moving_since.is_none() {
            // The flick began about when it left the resting spot.
            self.moving_since = Some(self.points[self.points.len() - 2].1);
        }
        // Resample; a lightly smoothed target keeps jitter out of the headings.
        loop {
            let last = *self.even.last().unwrap();
            let gap = p - last;
            if gap.length() < STEP_MM || self.even.len() >= 400 {
                break;
            }
            let next = last + gap.normalize() * STEP_MM;
            if self.even.len() >= 2 {
                let prev = last - self.even[self.even.len() - 2];
                self.turn += prev.angle_to(next - last).to_degrees();
            }
            self.even.push(next);
        }
    }

    /// Whether the path turned far enough, about a stable enough centre, to be a circle.
    fn spin(&self, need: f32) -> Option<Action> {
        if self.turn.abs() < need || self.even.len() < 8 {
            return None;
        }
        let c = self.even.iter().copied().sum::<Vec2>() / self.even.len() as f32;
        let n = self.even.len() as f32;
        let mean = self.even.iter().map(|p| p.distance(c)).sum::<f32>() / n;
        let var = self
            .even
            .iter()
            .map(|p| (p.distance(c) - mean).powi(2))
            .sum::<f32>()
            / n;
        if mean < 2.5 || var.sqrt() > mean * 0.42 {
            return None;
        }
        // With y down, a positive angle step is clockwise on screen.
        Some(Action::Spin {
            clockwise: self.turn > 0.0,
        })
    }

    /// The point half way along the recorded path.
    fn midway(&self) -> Vec2 {
        let total: f32 = self
            .points
            .windows(2)
            .map(|w| w[0].0.distance(w[1].0))
            .sum();
        let mut left = total * 0.5;
        for w in self.points.windows(2) {
            let len = w[0].0.distance(w[1].0);
            if len >= left && len > 0.0 {
                return w[0].0.lerp(w[1].0, left / len);
            }
            left -= len;
        }
        self.start()
    }

    /// Straight, fast and long enough to resolve without waiting for the lift.
    fn instant(&self) -> Option<Action> {
        let (p, t) = *self.points.last().unwrap();
        let chord = p - self.start();
        let len = chord.length();
        let since = self.moving_since?;
        if len < INSTANT_MM || self.points.len() < 3 || len / (t - since).max(1e-3) < INSTANT_SPEED
        {
            return None;
        }
        if self.turn.abs() > 24.0 {
            return None;
        }
        // Signed area between the path and the chord: jitter cancels, a curve does not.
        let dir = chord / len;
        let mut area = 0.0;
        let mut worst: f32 = 0.0;
        for w in self.points.windows(2) {
            let a = w[0].0 - self.start();
            let b = w[1].0 - self.start();
            let (ha, hb) = (dir.perp_dot(a), dir.perp_dot(b));
            area += (ha + hb) * 0.5 * (dir.dot(b) - dir.dot(a));
            worst = worst.max(hb.abs());
        }
        if (area / len).abs() > len * 0.02 || worst > len * 0.09 {
            return None;
        }
        let mid = self.midway();
        let bend = (mid - self.start()).angle_to(p - mid).to_degrees().abs();
        if bend > 9.0 {
            return None;
        }
        Some(classify(chord))
    }

    /// What lifting now would mean.
    fn on_release(&self) -> Option<Action> {
        if let Some(s) = self.spin(SPIN_RELEASE) {
            return Some(s);
        }
        if self.extent < TAP_MM || self.turn.abs() > FAILED_CIRCLE {
            return None;
        }
        Some(classify(self.farthest - self.start()))
    }

    fn predicted(&self) -> Option<Action> {
        if self.emitted.is_some() {
            return self.emitted;
        }
        if self.turn.abs() > 170.0 {
            return Some(Action::Spin {
                clockwise: self.turn > 0.0,
            });
        }
        self.on_release()
    }
}

/// The action for a straight stroke along `v` (screen space, y down).
pub fn classify(v: Vec2) -> Action {
    // Degrees away from straight up, 0 to 180.
    let from_up = v.x.atan2(-v.y).to_degrees().abs();
    if from_up <= VERTICAL_CONE {
        return Action::Jump;
    }
    if from_up >= 180.0 - VERTICAL_CONE {
        return Action::Roll;
    }
    let left = v.x < 0.0;
    let swing = if (from_up - 90.0).abs() <= LEVEL_BAND {
        if left {
            Swing::Left
        } else {
            Swing::Right
        }
    } else if from_up < 90.0 {
        if left {
            Swing::UpLeft
        } else {
            Swing::UpRight
        }
    } else if left {
        Swing::DownLeft
    } else {
        Swing::DownRight
    };
    Action::Slash(swing)
}

/// All the fingers on the glass.
#[derive(Default)]
pub struct Touches {
    pub layout: Layout,
    /// The finger steering, if any.
    stick: Option<(u64, Stick)>,
    strokes: Vec<Stroke>,
    /// Fingers that are down but ignored (spare thumbs, palms).
    ignored: Vec<u64>,
    actions: Vec<Action>,
}

impl Touches {
    pub fn new(layout: Layout) -> Touches {
        Touches {
            layout,
            ..Touches::default()
        }
    }

    pub fn down(&mut self, id: u64, pos: Vec2, t: f32) {
        self.forget(id);
        if self.layout.is_movement(pos.x) {
            if self.stick.is_none() {
                self.stick = Some((
                    id,
                    Stick {
                        origin: pos,
                        thumb: pos,
                        value: Vec2::ZERO,
                    },
                ));
            } else {
                self.ignored.push(id);
            }
        } else {
            if self.strokes.len() >= MAX_STROKES {
                // Make room by dropping a finger that is just resting there.
                match self.strokes.iter().position(|s| s.extent < TAP_MM) {
                    Some(i) => self.ignored.push(self.strokes.remove(i).id),
                    None => {
                        self.ignored.push(id);
                        return;
                    }
                }
            }
            self.strokes.push(Stroke::new(id, pos, t));
        }
    }

    pub fn moved(&mut self, id: u64, pos: Vec2, t: f32) {
        let radius = self.layout.stick_radius_mm.max(1.0);
        if let Some((sid, stick)) = &mut self.stick {
            if *sid == id {
                stick.thumb = pos;
                let mut d = pos - stick.origin;
                if d.length() > radius {
                    // The origin follows a thumb that wanders past the edge.
                    d = d.normalize() * radius;
                    stick.origin = pos - d;
                }
                let m = d.length() / radius;
                stick.value = if m <= DEADZONE {
                    Vec2::ZERO
                } else {
                    d.normalize() * ((m - DEADZONE) / (1.0 - DEADZONE)).min(1.0)
                };
                return;
            }
        }
        if let Some(s) = self.strokes.iter_mut().find(|s| s.id == id) {
            s.push(pos, t);
            if s.emitted.is_none() {
                if let Some(a) = s.spin(SPIN_LIVE).or_else(|| s.instant()) {
                    s.emitted = Some(a);
                    self.actions.push(a);
                }
            }
        }
    }

    pub fn up(&mut self, id: u64, pos: Vec2, t: f32) {
        if self.strokes.iter().any(|s| s.id == id) {
            self.moved(id, pos, t);
            if let Some(s) = self.strokes.iter().find(|s| s.id == id) {
                if s.emitted.is_none() {
                    if let Some(a) = s.on_release() {
                        self.actions.push(a);
                    }
                }
            }
        }
        self.forget(id);
    }

    /// The system took the finger away: nothing happens.
    pub fn cancel(&mut self, id: u64) {
        self.forget(id);
    }

    pub fn clear(&mut self) {
        self.stick = None;
        self.strokes.clear();
        self.ignored.clear();
        self.actions.clear();
    }

    fn forget(&mut self, id: u64) {
        if self.stick.is_some_and(|(s, _)| s == id) {
            self.stick = None;
        }
        self.strokes.retain(|s| s.id != id);
        self.ignored.retain(|i| *i != id);
    }

    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.actions)
    }

    pub fn stick(&self) -> Option<Stick> {
        self.stick.map(|(_, s)| s)
    }

    /// A stroke is being drawn right now (the camera holds still for it).
    pub fn gesturing(&self) -> bool {
        self.strokes.iter().any(|s| s.extent > 2.0)
    }

    pub fn strokes(&self) -> impl Iterator<Item = StrokeView<'_>> {
        self.strokes.iter().map(|s| StrokeView {
            points: &s.points,
            predicted: s.predicted(),
            resolved: s.emitted.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic generator; good enough for noise.
    struct Rng(u64);
    impl Rng {
        fn f(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn range(&mut self, a: f32, b: f32) -> f32 {
            a + (b - a) * self.f()
        }
        fn gauss(&mut self) -> f32 {
            let (u, v) = (self.f().max(1e-6), self.f());
            (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
        }
    }

    /// Feed a path (a function of 0..1) as a finger would report it, with jitter and thumb-like easing.
    fn play(
        t: &mut Touches,
        r: &mut Rng,
        id: u64,
        hz: f32,
        secs: f32,
        noise: f32,
        path: impl Fn(f32) -> Vec2,
    ) -> Vec<Action> {
        let n = (secs * hz).round().max(3.0) as usize;
        let mut jitter = |p: Vec2| p + Vec2::new(r.gauss(), r.gauss()) * noise;
        t.down(id, jitter(path(0.0)), 0.0);
        for i in 1..=n {
            let u = i as f32 / n as f32;
            let eased = u * 0.6 + u * u * (3.0 - 2.0 * u) * 0.4;
            let p = jitter(path(eased));
            if i == n {
                t.up(id, p, u * secs);
            } else {
                t.moved(id, p, u * secs);
            }
        }
        t.take_actions()
    }

    fn dir(from_up_deg: f32) -> Vec2 {
        let a = from_up_deg.to_radians();
        Vec2::new(a.sin(), -a.cos())
    }

    fn action_start(swap: bool) -> Vec2 {
        Vec2::new(if swap { 36.0 } else { 108.0 }, 45.0)
    }

    /// A stroke with a gentle bow of `bow` times its length.
    fn swipe(start: Vec2, from_up: f32, len: f32, bow: f32) -> impl Fn(f32) -> Vec2 {
        let d = dir(from_up);
        let n = Vec2::new(-d.y, d.x);
        move |u| start + d * (len * u) + n * (bow * len * 4.0 * u * (1.0 - u))
    }

    fn circle(centre: Vec2, rx: f32, ry: f32, a0: f32, sweep: f32) -> impl Fn(f32) -> Vec2 {
        move |u| {
            let a = a0 + sweep * u;
            centre + Vec2::new(a.cos() * rx, a.sin() * ry)
        }
    }

    const EIGHT: [(f32, Action); 8] = [
        (0.0, Action::Jump),
        (180.0, Action::Roll),
        (-90.0, Action::Slash(Swing::Left)),
        (90.0, Action::Slash(Swing::Right)),
        (-45.0, Action::Slash(Swing::UpLeft)),
        (45.0, Action::Slash(Swing::UpRight)),
        (-135.0, Action::Slash(Swing::DownLeft)),
        (135.0, Action::Slash(Swing::DownRight)),
    ];

    #[test]
    fn all_ten_gestures_both_hands_both_rates() {
        let mut r = Rng(7);
        for swap in [false, true] {
            for hz in [60.0, 120.0] {
                let mut t = Touches::new(Layout {
                    swap_hands: swap,
                    ..Layout::default()
                });
                for rep in 0..40 {
                    for (angle, want) in EIGHT {
                        let len = r.range(9.0, 30.0);
                        let secs = r.range(0.07, 0.28);
                        let got = play(
                            &mut t,
                            &mut r,
                            1,
                            hz,
                            secs,
                            0.15,
                            swipe(action_start(swap), angle, len, 0.0),
                        );
                        assert_eq!(
                            got,
                            vec![want],
                            "swap {swap} hz {hz} angle {angle} len {len} secs {secs} rep {rep}"
                        );
                    }
                    for clockwise in [true, false] {
                        let sweep = if clockwise { 1.0 } else { -1.0 } * 6.4;
                        let c = action_start(swap);
                        let got = play(
                            &mut t,
                            &mut r,
                            1,
                            hz,
                            0.4,
                            0.15,
                            circle(c, 11.0, 11.0, 1.0, sweep),
                        );
                        assert_eq!(got, vec![Action::Spin { clockwise }], "swap {swap} hz {hz}");
                    }
                }
            }
        }
    }

    #[test]
    fn human_diagonals_are_not_jumps() {
        let mut r = Rng(99);
        let mut t = Touches::new(Layout::default());
        let (mut vertical, mut wrong, mut none) = (0, 0, 0);
        for i in 0..1000 {
            let base = [45.0, -45.0, 135.0, -135.0][i % 4];
            let angle = base + r.gauss() * 8.0;
            let (len, secs, bow) = (r.range(8.0, 32.0), r.range(0.06, 0.3), r.gauss() * 0.03);
            let hz = if i % 8 < 4 { 60.0 } else { 120.0 };
            let got = play(
                &mut t,
                &mut r,
                1,
                hz,
                secs,
                0.2,
                swipe(action_start(false), angle, len, bow),
            );
            match got.as_slice() {
                [Action::Jump] | [Action::Roll] => vertical += 1,
                [a] if *a != classify(dir(base)) => wrong += 1,
                [_] => {}
                [] => none += 1,
                more => panic!("two actions from one stroke: {more:?}"),
            }
        }
        println!("diagonals: {vertical}/1000 read as jump or roll, {wrong} as another slash, {none} dropped");
        assert!(vertical < 10, "{vertical}");
        assert!(wrong < 40, "{wrong}");
        assert_eq!(none, 0);
    }

    #[test]
    fn circles_never_slash() {
        let mut r = Rng(5);
        let mut t = Touches::new(Layout::default());
        let (mut spins, mut slashes, mut lost) = (0, 0, 0);
        for i in 0..1000 {
            let radius = r.range(6.0, 27.0);
            let squash = r.range(0.75, 1.25);
            let sweep =
                r.range(320.0, 420.0_f32).to_radians() * if i % 2 == 0 { 1.0 } else { -1.0 };
            let secs = r.range(0.22, 0.8);
            let hz = if i % 4 < 2 { 60.0 } else { 120.0 };
            let a0 = r.range(0.0, std::f32::consts::TAU);
            let c = Vec2::new(108.0, 45.0);
            let got = play(
                &mut t,
                &mut r,
                1,
                hz,
                secs,
                0.2,
                circle(c, radius, radius * squash, a0, sweep),
            );
            match got.as_slice() {
                [Action::Spin { clockwise }] => {
                    assert_eq!(*clockwise, sweep > 0.0);
                    spins += 1;
                }
                [] => lost += 1,
                _ => slashes += 1,
            }
        }
        println!("circles: {spins}/1000 spins, {slashes} slashes, {lost} ignored");
        assert_eq!(slashes, 0);
        assert!(spins >= 990, "{spins}");
    }

    #[test]
    fn arcs_of_two_hundred_degrees_never_spin() {
        let mut r = Rng(11);
        let mut t = Touches::new(Layout::default());
        for i in 0..1000 {
            let radius = r.range(6.0, 27.0);
            let sweep = r.range(60.0, 200.0_f32).to_radians() * if i % 2 == 0 { 1.0 } else { -1.0 };
            let secs = r.range(0.1, 0.6);
            let a0 = r.range(0.0, 6.2);
            let got = play(
                &mut t,
                &mut r,
                1,
                120.0,
                secs,
                0.2,
                circle(Vec2::new(108.0, 45.0), radius, radius, a0, sweep),
            );
            assert!(
                got.len() <= 1 && !matches!(got.first(), Some(Action::Spin { .. })),
                "{got:?} at {radius} {sweep}"
            );
        }
    }

    #[test]
    fn taps_are_ignored() {
        let mut r = Rng(3);
        let mut t = Touches::new(Layout::default());
        for _ in 0..200 {
            let (a, l) = (r.range(-180.0, 180.0), r.range(0.0, 3.0));
            assert_eq!(
                play(
                    &mut t,
                    &mut r,
                    1,
                    60.0,
                    0.1,
                    0.1,
                    swipe(action_start(false), a, l, 0.0)
                ),
                vec![]
            );
        }
    }

    #[test]
    fn quick_strokes_resolve_before_the_lift_and_only_once() {
        let mut t = Touches::new(Layout::default());
        t.down(1, Vec2::new(100.0, 40.0), 0.0);
        for i in 1..=4 {
            t.moved(1, Vec2::new(100.0 + 5.0 * i as f32, 40.0), i as f32 / 60.0);
        }
        assert_eq!(t.take_actions(), vec![Action::Slash(Swing::Right)]);
        // The rest of the stroke is swallowed, even a turn back.
        t.moved(1, Vec2::new(100.0, 40.0), 0.2);
        t.up(1, Vec2::new(100.0, 70.0), 0.3);
        assert_eq!(t.take_actions(), vec![]);
        // And the next one follows at once.
        t.down(2, Vec2::new(100.0, 40.0), 0.31);
        t.up(2, Vec2::new(100.0, 30.0), 0.36);
        assert_eq!(t.take_actions(), vec![Action::Jump]);
    }

    #[test]
    fn stick_has_a_deadzone_and_a_drifting_origin() {
        let mut t = Touches::new(Layout::default());
        t.down(1, Vec2::new(30.0, 40.0), 0.0);
        t.moved(1, Vec2::new(30.8, 40.0), 0.1);
        assert_eq!(t.stick().unwrap().value, Vec2::ZERO);
        t.moved(1, Vec2::new(30.0 + 40.0, 40.0), 0.2);
        let s = t.stick().unwrap();
        assert!((s.value - Vec2::X).length() < 1e-4);
        assert!((s.origin.x - (70.0 - 11.0)).abs() < 1e-4, "{}", s.origin.x);
    }

    #[test]
    fn fingers_keep_their_zone_across_the_centre_line() {
        let mut t = Touches::new(Layout::default());
        t.down(1, Vec2::new(60.0, 40.0), 0.0);
        t.down(2, Vec2::new(90.0, 40.0), 0.0);
        t.moved(1, Vec2::new(120.0, 40.0), 0.05);
        t.moved(2, Vec2::new(40.0, 40.0), 0.05);
        assert!(
            t.stick().unwrap().value.x > 0.9,
            "movement is never dropped"
        );
        t.up(2, Vec2::new(30.0, 40.0), 0.1);
        assert_eq!(t.take_actions(), vec![Action::Slash(Swing::Left)]);
        assert!(t.stick().is_some());
    }

    #[test]
    fn palms_and_extra_fingers() {
        let mut t = Touches::new(Layout::default());
        // A thumb steering, a second finger beside it, a palm resting on the action side.
        t.down(1, Vec2::new(30.0, 40.0), 0.0);
        t.down(2, Vec2::new(40.0, 50.0), 0.0);
        t.down(3, Vec2::new(140.0, 60.0), 0.0);
        t.moved(2, Vec2::new(60.0, 50.0), 0.1);
        assert_eq!(t.stick().unwrap().value, Vec2::ZERO);
        // Two working fingers in the action half.
        t.down(4, Vec2::new(90.0, 40.0), 0.2);
        t.down(5, Vec2::new(120.0, 40.0), 0.2);
        t.up(4, Vec2::new(70.0, 40.0), 0.3);
        t.up(5, Vec2::new(120.0, 20.0), 0.3);
        assert_eq!(
            t.take_actions(),
            vec![Action::Slash(Swing::Left), Action::Jump]
        );
        t.up(3, Vec2::new(140.0, 60.5), 0.4);
        assert_eq!(t.take_actions(), vec![]);
        // A heap of resting fingers does not lock the action side.
        for i in 10..20 {
            t.down(i, Vec2::new(100.0, 70.0), 0.5);
        }
        t.down(30, Vec2::new(100.0, 40.0), 0.6);
        t.up(30, Vec2::new(100.0, 60.0), 0.7);
        assert_eq!(t.take_actions(), vec![Action::Roll]);
        t.cancel(1);
        assert!(t.stick().is_none());
    }
}
