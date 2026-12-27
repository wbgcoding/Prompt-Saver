// The time the PC was awake. `Instant` goes on counting on Windows while the PC sleeps, which
// would put the whole night into a recording that was running when the lid was closed.
use std::time::Duration;

/// A point on the clock that stands still while the PC sleeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AwakeInstant(u64);

impl AwakeInstant {
    pub(crate) fn now() -> Self {
        #[cfg(windows)]
        let ticks = unsafe { windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTimePrecise() };
        #[cfg(not(windows))]
        let ticks = {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            (START.get_or_init(std::time::Instant::now).elapsed().as_nanos() / 100) as u64
        };
        Self(ticks)
    }
    /// In units of 100 ns, the unit of the video timestamps.
    pub(crate) fn elapsed_ticks(&self) -> i64 {
        Self::now().0.saturating_sub(self.0) as i64
    }
    pub(crate) fn saturating_since(&self, earlier: Self) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0).saturating_mul(100))
    }
}

impl std::ops::Add<Duration> for AwakeInstant {
    type Output = Self;
    fn add(self, d: Duration) -> Self {
        Self(self.0 + (d.as_nanos() / 100) as u64)
    }
}
