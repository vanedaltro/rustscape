//! How long work takes.

use std::time::{Duration, Instant};

/// Whether the program can ask for the time. In a browser, asking would end it.
const HAS_CLOCK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));

/// Measures the time from its start. Without a clock, no time passes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stopwatch(Option<Instant>);

impl Stopwatch {
    pub fn start() -> Self {
        Self(HAS_CLOCK.then(Instant::now))
    }

    /// The time from another start to this one.
    pub fn since(self, earlier: Self) -> Duration {
        let both = self.0.zip(earlier.0);
        both.map_or(Duration::ZERO, |(own, earlier)| own.saturating_duration_since(earlier))
    }

    pub fn elapsed(self) -> Duration {
        self.0.map_or(Duration::ZERO, |start| start.elapsed())
    }
}
