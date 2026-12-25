//! Absorb early wakeups before sampling the head pose on slow refresh modes.
//! A phase-locked deadline follows the runtime, never a fixed 60 Hz assumption.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Pacer {
    phase: Option<Instant>,
    period: Duration,
}
impl Pacer {
    pub fn deadline(&mut self, wake: Instant, period: Duration, busy: Duration) -> Instant {
        // Leave high refresh modes and frames under load entirely to OpenXR.
        if !(Duration::from_millis(15)..=Duration::from_millis(20)).contains(&period)
            || busy > period / 3
        {
            self.phase = None;
            return wake;
        }
        let previous = self.phase.replace(wake);
        let changed = self.period != period;
        self.period = period;
        let Some(last) = previous.filter(|_| !changed) else {
            return wake;
        };
        let expected = last + period;
        let error = wake.max(expected) - wake.min(expected);
        if error > period / 3 {
            return wake;
        }
        // Slew slowly through jitter, reset immediately after a discontinuity.
        let adjustment = error / 16;
        let tracked = if wake < expected {
            expected - adjustment
        } else {
            expected + adjustment
        };
        self.phase = Some(tracked);
        (tracked + period / 7).clamp(wake, wake + period / 4)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_frames_and_rate_changes_are_never_held() {
        let mut p = Pacer::default();
        let t = Instant::now();
        let d = Duration::from_millis(16);
        let z = Duration::ZERO;
        assert_eq!(p.deadline(t, d, z), t);
        let early = t + d - Duration::from_millis(1);
        let next = p.deadline(early, d, z);
        assert!(next > t + d && next <= early + d / 4);
        let late = t + d * 2 + Duration::from_millis(4);
        assert_eq!(p.deadline(late, d, z), late);
        assert_eq!(p.deadline(t + d * 3, d, d / 2), t + d * 3);
        assert_eq!(p.deadline(t + d * 4, d / 2, z), t + d * 4);
        assert_eq!(p.deadline(t + d * 7, d, z), t + d * 7);
    }
}
