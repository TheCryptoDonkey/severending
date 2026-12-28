//! A stall coming down or getting up, or a crowded night in which everybody is looking for their other half, must not cost a phone a frame: no
//! memory is asked for, and the ways are found quickly.

mod common;
use common::*;
use sev_sim::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::{Duration, Instant};

struct Counting;
thread_local! {
    /// Per thread, because the tests run side by side.
    static ASKED: Cell<usize> = const { Cell::new(0) };
}

fn ask() {
    ASKED.set(ASKED.get() + 1);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ask();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        System.dealloc(at, layout)
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ask();
        System.realloc(at, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn stalls_come_down_and_get_up_without_a_hitch() {
    let mut s = sim(2, Scenario::Stress, 8);
    // Every buffer reaches its size, and no stall has moved yet.
    run(&mut s, 120);
    let (mut asked, mut turns) = (0, 0);
    let (mut usual, mut turning) = (Duration::ZERO, Vec::new());
    let ticks = 2400;
    for tick in 0..ticks {
        if tick % 600 == 0 {
            for (i, stall) in s.world_mut().stalls.iter_mut().enumerate() {
                *stall = Stall::Falling { t: i as f32 * 5.0 * DT };
            }
        }
        // Up again sooner than the rules have it, to see more of both.
        if tick % 600 == 300 {
            s.world_mut().stalls = [0.1, 0.2, 0.3, 0.4].map(|left| Stall::Down { left });
        }
        let before = s.world().fallen_stalls();
        let (count, start) = (ASKED.get(), Instant::now());
        s.step(&[]);
        let took = start.elapsed();
        asked += ASKED.get() - count;
        if s.world().fallen_stalls() != before {
            turns += 1;
            turning.push(took);
        } else {
            usual += took;
        }
    }
    turning.sort();
    println!(
        "{turns} ticks with a stall landing or lifting: {:.3} ms in the middle, {:.3} ms at worst; {:.3} ms on others",
        turning[turning.len() / 2].as_secs_f64() * 1e3,
        turning.last().unwrap().as_secs_f64() * 1e3,
        usual.as_secs_f64() * 1e3 / (ticks - turns) as f64
    );
    assert!(turns >= 24, "{turns}");
    assert_eq!(asked, 0, "memory was asked for in the middle of play");
    // The middle one, because the machine may be busy with something else.
    let limit = if cfg!(debug_assertions) { 3.0 } else { 1.0 };
    assert!(turning[turning.len() / 2].as_secs_f64() * 1e3 < limit);
}

/// Two people cutting everything for two whole nights. In each a list may still find its size once or twice.
#[test]
fn a_crowded_night_is_no_heavier_than_a_crowded_run() {
    let mut crowded = Vec::new();
    for seed in [8, 9] {
        crowded_night(seed, &mut crowded);
    }
    crowded.sort();
    let at = |share: f32| crowded[((crowded.len() - 1) as f32 * share) as usize].as_secs_f64() * 1e3;
    println!("{} ticks with 70 pieces or more: {:.3} ms in the middle, {:.3} ms at 99 in 100", crowded.len(), at(0.5), at(0.99));
    assert!(crowded.len() > 3000, "{}", crowded.len());
    let limit = if cfg!(debug_assertions) { 3.0 } else { 1.0 };
    assert!(at(0.5) < limit);
}

fn crowded_night(seed: u64, crowded: &mut Vec<std::time::Duration>) {
    let mut s = sim(2, Scenario::Night, seed);
    let mut rng = sev_sim::rng::Rng::new(seed);
    let mut inputs = [PlayerInput::default(); 2];
    let (mut asked, mut told) = (0, Vec::new());
    while s.world().over.is_none() {
        for p in &mut s.world_mut().players {
            p.balance = 3;
        }
        inputs.iter_mut().for_each(|i| {
            random_input(&mut rng, i);
        });
        let (count, start) = (ASKED.get(), Instant::now());
        s.step(&inputs);
        let took = start.elapsed();
        // Where it asks: what there was then, and what had just happened.
        let new = ASKED.get() - count;
        if new > 0 {
            let w = s.world();
            told.push(format!(
                "tick {}: {new}, {} pieces, {} running home, {:?}",
                w.tick,
                w.pieces.len(),
                s.homeward().count(),
                s.events()
            ));
        }
        if s.world().pieces.len() >= 70 {
            asked += new;
            crowded.push(took);
        }
    }
    assert!(asked < 5, "memory was asked for {asked} times\n{}", told.join("\n"));
    println!("night {seed}: memory asked for {asked} times");
}
