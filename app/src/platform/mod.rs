//! Everything the operating system does for the game.

pub mod bt;
pub mod haptics;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub mod bt_android;
#[cfg(target_os = "android")]
pub mod lifecycle;

pub trait Platform {
    /// Hold the display on while a run is going.
    fn keep_screen_on(&mut self, _on: bool) {}
    /// Let room announcements through while nearby play is in use (Android's multicast lock).
    fn nearby(&mut self, _on: bool) {}
    fn bluetooth(&mut self) -> Option<&mut dyn bt::Radio> {
        None
    }
    fn vibrate(&mut self, _ms: u32, _amplitude: u8) {}
    fn has_vibrator(&self) -> bool {
        false
    }
}

/// Desktop and screenshots.
pub struct Desktop;

impl Platform for Desktop {}
