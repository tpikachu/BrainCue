//! The session clock: milliseconds since the session started, monotonic.
//! Question events, provider timings and the latency record all use it, so
//! their times can be subtracted from each other.
//!
//! It runs on `tokio::time::Instant`, so the offline benchmark can run with
//! tokio's paused time: simulated latencies then take no wall time and every
//! run gives the same numbers.

use tokio::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct SessionClock {
    origin: Instant,
}

impl SessionClock {
    pub fn start() -> SessionClock {
        SessionClock { origin: Instant::now() }
    }

    /// Milliseconds since the session started (fractional).
    pub fn now_ms(&self) -> f64 {
        self.origin.elapsed().as_secs_f64() * 1000.0
    }

    /// The `Instant` at a session-clock time.
    pub fn at(&self, ms: f64) -> Instant {
        self.origin + std::time::Duration::from_secs_f64(ms.max(0.0) / 1000.0)
    }
}

impl Default for SessionClock {
    fn default() -> Self {
        SessionClock::start()
    }
}
