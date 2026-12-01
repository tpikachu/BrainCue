//! The heal loop: read the window's real capture affinity and restore it when
//! something cleared it (a hide, a remote-desktop viewer). Off-thread, so UI
//! work can never delay it; restores with the raw call only.
//!
//! The loop's period is the exposure window, so its schedule matters:
//! - [`HealSchedule::TimerPeriod`] (2.x/M0): `timeBeginPeriod(1)` + `Sleep(1)`.
//!   ~1.5 ms heals, but it raises the timer resolution system-wide while the
//!   bar exists (a power cost on laptops).
//! - [`HealSchedule::Sleep`]: `Sleep(1)` at the default resolution (~15.6 ms).
//! - [`HealSchedule::HighRes`]: a high-resolution waitable timer
//!   (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, Windows 10 1803+) with a period
//!   of 1–15 ms, for THIS thread only, without changing the system-wide
//!   resolution. Longer periods trade heal latency for fewer wake-ups.
//!
//! M1 measured them (idle CPU, wake-ups, heal latency) — see results/M1.md.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealSchedule {
    TimerPeriod,
    Sleep,
    /// High-resolution waitable timer, period in ms (1–15).
    HighRes(u8),
}

impl HealSchedule {
    /// `timer-period`, `sleep`, `high-res` (1 ms) or `high-res-<N>ms`.
    pub fn parse(s: &str) -> Option<HealSchedule> {
        match s {
            "timer-period" => Some(HealSchedule::TimerPeriod),
            "sleep" => Some(HealSchedule::Sleep),
            "high-res" => Some(HealSchedule::HighRes(1)),
            _ => {
                let n: u8 = s.strip_prefix("high-res-")?.strip_suffix("ms")?.parse().ok()?;
                (1..=15).contains(&n).then_some(HealSchedule::HighRes(n))
            }
        }
    }
    pub fn name(self) -> String {
        match self {
            HealSchedule::TimerPeriod => "timer-period".into(),
            HealSchedule::Sleep => "sleep".into(),
            HealSchedule::HighRes(n) => format!("high-res-{n}ms"),
        }
    }
}

/// One restore, reported off the loop's thread.
#[derive(Clone, Debug)]
pub struct HealEvent {
    /// How many heals so far.
    pub n: u64,
    /// The affinity the OS reported before the restore.
    pub prev: u32,
    /// Whether the restore call succeeded.
    pub ok: bool,
    /// Microseconds since the healer started.
    pub at_us: u64,
}

/// A running heal loop. Dropping it does not stop it; call [`Healer::stop`].
pub struct Healer {
    pub schedule: HealSchedule,
    /// Loop iterations (timer wake-ups) so far.
    pub wakeups: Arc<AtomicU64>,
    pub heals: Arc<AtomicU64>,
    /// When the last heal happened (µs since start), for the self-strip bench.
    pub last_heal_us: Arc<AtomicU64>,
    pub started: Instant,
    stop: Arc<AtomicBool>,
}

impl Healer {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Start healing `raw`. `on_heal` runs on the loop's thread after a restore
    /// (keep it cheap — send to a channel).
    pub fn start(raw: isize, schedule: HealSchedule, on_heal: impl Fn(HealEvent) + Send + 'static) -> Healer {
        let wakeups = Arc::new(AtomicU64::new(0));
        let heals = Arc::new(AtomicU64::new(0));
        let last_heal_us = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let (w, h, l, s) = (wakeups.clone(), heals.clone(), last_heal_us.clone(), stop.clone());
        std::thread::Builder::new()
            .name("bc-stealth-heal".into())
            .spawn(move || imp::run(raw, schedule, started, w, h, l, s, on_heal))
            .expect("heal thread");
        Healer {
            schedule,
            wakeups,
            heals,
            last_heal_us,
            started,
            stop,
        }
    }
}

/// The self-strip bench (2.x `healbench3`): clear the flag `n` times from
/// another thread and time each restore. Returns the heal latencies in ms.
pub fn bench(raw: isize, healer: &Healer, n: u32, gap_ms: u64) -> Vec<f64> {
    let mut lat = Vec::new();
    for _ in 0..n {
        std::thread::sleep(std::time::Duration::from_millis(gap_ms));
        let before = healer.last_heal_us.load(Ordering::Acquire);
        let strip = Instant::now();
        if !crate::set_excluded(raw, false) {
            continue;
        }
        let deadline = strip + std::time::Duration::from_millis(500);
        while Instant::now() < deadline {
            let l = healer.last_heal_us.load(Ordering::Acquire);
            if l != before {
                let strip_us = strip.duration_since(healer.started).as_micros() as u64;
                lat.push(l.saturating_sub(strip_us) as f64 / 1000.0);
                break;
            }
            std::thread::yield_now();
        }
    }
    lat
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::{affinity, set_excluded, EXCLUDE};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
    use windows::Win32::System::Threading::{
        CreateWaitableTimerExW, SetWaitableTimer, Sleep, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        INFINITE, TIMER_ALL_ACCESS,
    };

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run(
        raw: isize,
        schedule: HealSchedule,
        started: Instant,
        wakeups: Arc<AtomicU64>,
        heals: Arc<AtomicU64>,
        last: Arc<AtomicU64>,
        stop: Arc<AtomicBool>,
        on_heal: impl Fn(HealEvent),
    ) {
        let timer: Option<HANDLE> = match schedule {
            HealSchedule::HighRes(_) => unsafe {
                CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).ok()
            },
            _ => None,
        };
        if schedule == HealSchedule::TimerPeriod {
            unsafe {
                timeBeginPeriod(1);
            }
        }
        // The period, relative (negative), in 100 ns units.
        let due: i64 = match schedule {
            HealSchedule::HighRes(n) => -10_000 * n as i64,
            _ => -10_000,
        };
        while !stop.load(Ordering::Relaxed) {
            if let Some(aff) = affinity(raw) {
                if aff != EXCLUDE {
                    let ok = set_excluded(raw, true);
                    let at = started.elapsed().as_micros() as u64;
                    last.store(at, Ordering::Release);
                    let n = heals.fetch_add(1, Ordering::Relaxed) + 1;
                    on_heal(HealEvent {
                        n,
                        prev: aff,
                        ok,
                        at_us: at,
                    });
                }
            }
            wakeups.fetch_add(1, Ordering::Relaxed);
            unsafe {
                match timer {
                    Some(t) if SetWaitableTimer(t, &due, 0, None, None, false).is_ok() => {
                        WaitForSingleObject(t, INFINITE);
                    }
                    _ => Sleep(1),
                }
            }
        }
        unsafe {
            if let Some(t) = timer {
                let _ = CloseHandle(t);
            }
            if schedule == HealSchedule::TimerPeriod {
                timeEndPeriod(1);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run(
        _raw: isize,
        _schedule: HealSchedule,
        _started: Instant,
        _wakeups: Arc<AtomicU64>,
        _heals: Arc<AtomicU64>,
        _last: Arc<AtomicU64>,
        _stop: Arc<AtomicBool>,
        _on_heal: impl Fn(HealEvent),
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::HealSchedule;

    #[test]
    fn schedule_names_round_trip() {
        for s in [
            HealSchedule::TimerPeriod,
            HealSchedule::Sleep,
            HealSchedule::HighRes(1),
            HealSchedule::HighRes(4),
        ] {
            assert_eq!(HealSchedule::parse(&s.name()), Some(s));
        }
        assert_eq!(HealSchedule::parse("high-res"), Some(HealSchedule::HighRes(1)));
        for bad in ["nope", "high-res-0ms", "high-res-16ms", "high-res-3"] {
            assert_eq!(HealSchedule::parse(bad), None, "{bad}");
        }
    }
}
