//! Where the animations of a box are on the window's frame clock (LLP 1055.003).
use super::*;
use exact_core_plan::paint::since_start;

/// The time of the session at which the animations of a box start.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Start {
    pub at: u32,
    /// Where the session clock reads zero, as [`Clock`].
    pub zero: Clock,
}

/// Microseconds of `g_get_monotonic_time`, the clock of GTK's frames.
pub type Clock = i64;

/// Where a clock that began at `origin` reads zero. Both are the system's monotonic clock.
pub fn zero(origin: std::time::Instant) -> Clock {
    glib::monotonic_time() - origin.elapsed().as_micros() as Clock
}

impl Start {
    /// The start and the time since it, in seconds of the frame clock.
    fn on_frames(self, now: Clock) -> [f64; 2] {
        let elapsed = since_start((now - self.zero) as f64 / 1e3, self.at) / 1e3;
        [now as f64 / 1e6 - elapsed, elapsed]
    }
}

#[cfg(test)]
impl Player {
    pub fn zero(&self) -> Clock {
        let state = self.state.borrow();
        let mut starts = state.boxes.values().filter_map(|m| m.start.as_ref());
        starts.next().unwrap().zero
    }

    /// Stop the clock at this second of the session, and give the time of a frame then.
    pub fn hold_clock(&self, seconds: f64) -> f64 {
        let now = self.zero() + (seconds * 1e6) as Clock;
        self.state.borrow_mut().now = Some(now);
        now as f64 / 1e6
    }
}

impl State {
    /// With animations off, a list that ends is over at once, and an endless one never starts. A
    /// list that follows a drag still does: the finger moves it, not the clock.
    pub(super) fn animate(&mut self, key: u64) {
        let moved = &self.boxes[&key];
        let (mut list, follows) = (moved.animations.clone(), moved.follows);
        let start = moved.start.as_deref().filter(|_| follows.is_none());
        let still = self.still && follows.is_none();
        if still {
            crate::end_at_once(&mut list);
        }
        let bound = follows.map(|f| (f.timeline, f.range));
        // `exact check` admits only the lists that the engine reads.
        let _ = match start.filter(|_| !still) {
            Some(start) => {
                // The clock takes over from a drag at the start and not where the drag left off.
                self.engine.set_animation_timeline(key, None);
                let restart = self.starts.insert(key, start.at) != Some(start.at);
                let [from, elapsed] = start.on_frames(self.clock());
                (self.engine).set_animations_at(key, &list, from, elapsed, restart)
            }
            None => {
                if start.is_none() {
                    self.starts.remove(&key);
                }
                self.engine.set_animations(key, &list)
            }
        };
        self.engine.set_animation_timeline(key, bound);
    }

    /// The engine rests between two frames, so its own time can be long past.
    fn clock(&self) -> Clock {
        #[cfg(test)]
        if let Some(now) = self.now {
            return now;
        }
        glib::monotonic_time()
    }
}
