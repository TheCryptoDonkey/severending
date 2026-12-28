//! What happened, and how it should feel.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    Tap,
    /// Into somebody, and into somebody with a roll.
    Bump,
    Shoulder,
    Cut,
    Land,
    Rescued,
    Hit,
    Down,
}

impl Pulse {
    /// Length in milliseconds and strength 1 to 255.
    pub fn shape(self) -> (u32, u8) {
        match self {
            Pulse::Tap => (8, 60),
            Pulse::Bump => (12, 40),
            Pulse::Shoulder => (16, 70),
            Pulse::Cut => (16, 130),
            Pulse::Land => (20, 90),
            Pulse::Rescued => (40, 180),
            Pulse::Hit => (70, 230),
            Pulse::Down => (180, 255),
        }
    }
}
