//! The output device: a thin shell that lets rodio pull blocks from the engine.

use crate::mixer::{Engine, Shared};
use rodio::Source;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PULL: usize = 512;

struct Feed {
    engine: Arc<Mutex<Engine>>,
    shared: Arc<Shared>,
    buf: [f32; PULL],
    at: usize,
}

impl Iterator for Feed {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == PULL {
            // Only a stream being replaced can contend for the engine.
            match self.engine.try_lock() {
                Ok(mut e) => e.render(&mut self.buf),
                Err(_) => {
                    self.buf = [0.0; PULL];
                    self.shared.beats.fetch_add(1, Relaxed);
                }
            }
            self.at = 0;
        }
        let s = self.buf[self.at];
        self.at += 1;
        Some(s)
    }
}

impl Source for Feed {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        crate::dsp::SR as u32
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Open the default device and start pulling. rodio converts rate and channels.
pub fn open(engine: &Arc<Mutex<Engine>>, shared: &Arc<Shared>) -> Option<rodio::OutputStream> {
    let (stream, handle) = match rodio::OutputStream::try_default() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("audio unavailable ({e}); running silently");
            return None;
        }
    };
    let feed = Feed {
        engine: Arc::clone(engine),
        shared: Arc::clone(shared),
        buf: [0.0; PULL],
        at: PULL,
    };
    match handle.play_raw(feed) {
        Ok(()) => Some(stream),
        Err(e) => {
            log::warn!("audio stream failed ({e}); running silently");
            None
        }
    }
}
