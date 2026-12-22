//! Background work. A job runs on a worker thread and returns a closure that
//! is applied to the app on the UI thread, so the UI never blocks and never
//! shares state across threads.

use crate::app::App;
use std::sync::mpsc::{Receiver, Sender, channel};

pub type Apply = Box<dyn FnOnce(&mut App) + Send>;

#[derive(Clone)]
pub struct Jobs {
    tx: Sender<Apply>,
    ctx: eframe::egui::Context,
}

impl Jobs {
    pub fn new(ctx: eframe::egui::Context) -> (Jobs, Receiver<Apply>) {
        let (tx, rx) = channel();
        (Jobs { tx, ctx }, rx)
    }

    /// Run `f` on a new thread; its result is applied on the UI thread.
    pub fn run(&self, f: impl FnOnce() -> Apply + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let apply = f();
            let _ = tx.send(apply);
            ctx.request_repaint();
        });
    }

    /// Send an update from inside a running job (progress).
    pub fn send(&self, apply: Apply) {
        let _ = self.tx.send(apply);
        self.ctx.request_repaint();
    }
}

/// At most this many game downloads (installs, updates, a replay's build) at
/// once (2026-11-19: the request: "make the launcher download at most three
/// updates concurrently"); the others wait for a free slot in the order of
/// their [`Turn`] (2026-11-29: updates in the order the library shows the
/// games, what the player asked for before them all).
pub const MAX_DOWNLOADS: usize = 3;

static SLOTS: Slots = Slots::new(MAX_DOWNLOADS);
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A place in the download queue: the lowest goes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(bool, u64);

impl Turn {
    /// The next place, taken on the UI thread when the download is asked for
    /// (not when its worker thread gets going, which is a race). `quiet` (a
    /// background update) waits behind everything the player asked for.
    pub fn next(quiet: bool) -> Turn {
        Turn(quiet, NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

/// A counting semaphore whose waiters go in [`Turn`] order.
pub struct Slots {
    /// (slots in use, the turns waiting)
    used: std::sync::Mutex<(usize, std::collections::BTreeSet<Turn>)>,
    freed: std::sync::Condvar,
    max: usize,
}

/// A held slot; dropping it frees the slot.
pub struct Slot(&'static Slots);

impl Drop for Slot {
    fn drop(&mut self) {
        let mut u = self.0.used.lock().unwrap_or_else(|e| e.into_inner());
        u.0 -= 1;
        self.0.freed.notify_all();
    }
}

impl Slots {
    pub const fn new(max: usize) -> Slots {
        Slots { used: std::sync::Mutex::new((0, std::collections::BTreeSet::new())), freed: std::sync::Condvar::new(), max }
    }

    /// A slot now, if one is free and nobody before `turn` is waiting.
    pub fn try_take(&'static self, turn: Turn) -> Option<Slot> {
        let mut u = self.used.lock().unwrap_or_else(|e| e.into_inner());
        (u.0 < self.max && u.1.first().is_none_or(|f| *f > turn)).then(|| {
            u.0 += 1;
            Slot(self)
        })
    }

    /// Wait for a slot: the lowest turn waiting gets the next free one.
    pub fn take(&'static self, turn: Turn) -> Slot {
        let mut u = self.used.lock().unwrap_or_else(|e| e.into_inner());
        u.1.insert(turn);
        while u.0 >= self.max || u.1.first() != Some(&turn) {
            u = self.freed.wait(u).unwrap_or_else(|e| e.into_inner());
        }
        u.1.remove(&turn);
        u.0 += 1;
        self.freed.notify_all();
        Slot(self)
    }
}

/// A download slot for `turn`: at once when one is free, else `waiting` runs
/// first (to say so) and the call blocks until it is this turn's.
pub fn download_slot(turn: Turn, waiting: impl FnOnce()) -> Slot {
    match SLOTS.try_take(turn) {
        Some(s) => s,
        None => {
            waiting();
            SLOTS.take(turn)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn never_more_than_max_at_once() {
        static S: Slots = Slots::new(3);
        static NOW: AtomicUsize = AtomicUsize::new(0);
        static PEAK: AtomicUsize = AtomicUsize::new(0);
        let threads: Vec<_> = (0..10)
            .map(|_| {
                std::thread::spawn(|| {
                    let _s = S.take(Turn::next(false));
                    let n = NOW.fetch_add(1, Ordering::SeqCst) + 1;
                    PEAK.fetch_max(n, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    NOW.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(PEAK.load(Ordering::SeqCst), 3);
        let held: Vec<Slot> = (0..3).map(|_| S.try_take(Turn::next(false)).unwrap()).collect();
        assert!(S.try_take(Turn::next(false)).is_none());
        drop(held);
        assert!(S.try_take(Turn::next(false)).is_some());
    }

    /// Waiters go by turn, not by arrival: what the player asked for first,
    /// then the background updates in the order they were queued.
    #[test]
    fn waiters_go_in_turn_order() {
        static S: Slots = Slots::new(1);
        static ORDER: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
        let held = S.try_take(Turn::next(false)).unwrap();
        let turns = [(1, Turn::next(true)), (2, Turn::next(true)), (3, Turn::next(true))];
        let asked = Turn::next(false);
        // They arrive in the wrong order: the last update first, the player's last.
        let mut threads = Vec::new();
        for (n, t) in turns.iter().rev().copied().chain([(0, asked)]) {
            threads.push(std::thread::spawn(move || {
                let _s = S.take(t);
                ORDER.lock().unwrap().push(n);
            }));
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        drop(held);
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(*ORDER.lock().unwrap(), [0, 1, 2, 3]);
    }
}
