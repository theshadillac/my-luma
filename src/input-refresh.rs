//! Refresh only HDMI status, without reloading apps or queueing repeated reads.
use crate::model::Input;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Refresh {
    next: Option<Instant>,
    in_flight: bool,
    pending: Option<Vec<Input>>,
    /// Home has gone a minute without a key: read less often (B199).
    idle: bool,
}

impl Refresh {
    const INTERVAL: Duration = Duration::from_secs(2);
    /// Between reads while Home is idle (B199).
    const IDLE_INTERVAL: Duration = Duration::from_secs(30);
    const RETRY: Duration = Duration::from_secs(10);

    fn interval(&self) -> Duration {
        if self.idle {
            Self::IDLE_INTERVAL
        } else {
            Self::INTERVAL
        }
    }

    /// Whether to read HDMI status now. Every 2 s while Home is in use, every 30 s once it is
    /// `idle`, and at once on the first key after that.
    pub fn due(&mut self, now: Instant, active: bool, idle: bool) -> bool {
        if !active {
            self.next = None;
            self.idle = false;
            return false;
        }
        if self.idle && !idle && !self.in_flight {
            self.next = Some(now);
        }
        self.idle = idle;
        if self.in_flight || now < *self.next.get_or_insert(now + self.interval()) {
            return false;
        }
        self.in_flight = true;
        true
    }

    pub fn completed(
        &mut self,
        now: Instant,
        result: Result<Vec<Input>, String>,
    ) -> Result<(), String> {
        self.in_flight = false;
        self.next = Some(
            now + if result.is_ok() {
                self.interval()
            } else {
                Self::RETRY
            },
        );
        self.pending = Some(result?);
        Ok(())
    }

    /// Keep the latest snapshot until the current interaction has finished.
    pub fn take_pending(&mut self, ready: bool) -> Option<Vec<Input>> {
        ready.then(|| self.pending.take()).flatten()
    }

    /// A later complete inventory already contains newer input data.
    pub fn superseded(&mut self, now: Instant) {
        self.pending = None;
        self.next = Some(now + self.interval());
    }
}
