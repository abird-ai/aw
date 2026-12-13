//! Presentation liveness only. The ticket owners check windows and grants.
use super::{Duration, Instant};

const ACK_TTL: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
pub(super) enum Confirmation {
    Waiting,
    Requested(Instant),
    Acknowledged(Instant),
}

impl Confirmation {
    pub(super) fn request(&mut self) {
        if matches!(self, Self::Waiting) {
            *self = Self::Requested(Instant::now());
        }
    }

    // Body reads and authority checks can stall or complete out of order.
    pub(super) fn heartbeat(&mut self, received: Instant) -> &'static str {
        if let Self::Requested(since) | Self::Acknowledged(since) = *self {
            if received > since {
                *self = Self::Acknowledged(received);
            }
        }
        self.state()
    }

    pub(super) fn fresh(self) -> bool {
        matches!(self, Self::Acknowledged(at) if at.elapsed() <= ACK_TTL)
    }

    pub(super) fn state(self) -> &'static str {
        if self.fresh() {
            "accepted"
        } else {
            "confirming"
        }
    }

    #[cfg(test)]
    pub(super) fn expire_for_test(&mut self) {
        *self = Self::Acknowledged(Instant::now() - ACK_TTL - Duration::from_millis(10));
    }
}
