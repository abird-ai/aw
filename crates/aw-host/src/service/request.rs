//! Per-request limits borrowed from the embedding owner, independent of grants.

use super::CallContext;
use aw_agent_core::{CancellationToken, Error, Result};
use std::future::{pending, Future};
use tokio::time::Instant;

/// A request bound to the original caller, cancellation and admission budget.
/// Copies share the same owner; there is no local balance to reset. No
/// conversion back to an unscoped context: an operation must explicitly
/// support request limits before it can be used with a scoped call. This is
/// not a role port: an adapter must still check which operations it may expose.
#[derive(Clone, Copy)]
pub struct ScopedCall<'a> {
    pub(super) origin: CallContext<'a>,
    deadline: Option<Instant>,
    cancellation: Option<&'a CancellationToken>,
    charge: Option<&'a (dyn Fn() -> Result<()> + Sync)>,
}

impl<'a> CallContext<'a> {
    /// Bind the authenticated origin to its owner's absolute deadline and stop
    /// signal. `charge` admits one service call against the original shared
    /// budget. The service charges once at entry (including receipt lookup or
    /// replay), not once per internal Store wake. A spent admission is not
    /// refunded on later refusal. This is not a model/tool payment or grant.
    /// Supply the owner's capability, not a balance copied from a request.
    pub fn for_request(
        self,
        cancellation: &'a CancellationToken,
        deadline: Instant,
        charge: &'a (dyn Fn() -> Result<()> + Sync),
    ) -> ScopedCall<'a> {
        ScopedCall {
            origin: self,
            deadline: Some(deadline),
            cancellation: Some(cancellation),
            charge: Some(charge),
        }
    }
}

impl<'a> From<&CallContext<'a>> for ScopedCall<'a> {
    fn from(origin: &CallContext<'a>) -> Self {
        Self {
            origin: *origin,
            deadline: None,
            cancellation: None,
            charge: None,
        }
    }
}

impl<'a> From<&ScopedCall<'a>> for ScopedCall<'a> {
    fn from(call: &ScopedCall<'a>) -> Self {
        *call
    }
}

impl ScopedCall<'_> {
    /// Narrow the request deadline, never restart a relative timeout.
    #[must_use]
    pub fn narrow_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(
            self.deadline
                .map_or(deadline, |parent| parent.min(deadline)),
        );
        self
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(super) fn cancellation(&self) -> Option<&CancellationToken> {
        self.cancellation
    }

    pub(super) fn check(&self) -> Result<()> {
        if self
            .cancellation
            .is_some_and(CancellationToken::is_cancelled)
        {
            return Err(Error::Cancelled);
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    // Only the admitted copy can cross internal layers without another charge.
    // The original caller's copy still charges on its next public call.
    pub(super) fn enter(mut self) -> Result<Self> {
        self.check()?;
        if let Some(charge) = self.charge.take() {
            charge()?;
            self.check()?;
        }
        Ok(self)
    }

    /// Admit one call immediately before entering an original, separately
    /// authorized native port. Once an effectful owner is entered, retain it
    /// through settlement. Do not poll this window instead of its receipt.
    /// For a Service facet, pass `self` directly rather than charging twice.
    pub fn admit_port(self) -> Result<()> {
        self.enter().map(|_| ())
    }

    /// Run a synchronous, effect-free inspection on its original typed port.
    /// Recheck before disclosing its value. The window supplies no port or grant.
    pub fn read_port<T>(self, read: impl FnOnce() -> Result<T>) -> Result<T> {
        self.admit_port()?;
        let value = read()?;
        self.check()?;
        Ok(value)
    }

    pub(super) fn read<T>(self, read: impl FnOnce(CallContext<'_>) -> Result<T>) -> Result<T> {
        self.read_port(|| read(self.origin))
    }

    // Detachable observation. An input handoff may also use this once the original
    // owner guarantees completion survives loss of the observing future.
    pub(super) async fn watch<T>(self, wait: impl Future<Output = Result<T>>) -> Result<T> {
        self.enter()?;
        let Some(deadline) = self.deadline else {
            return wait.await;
        };
        let stop = async {
            match self.cancellation {
                Some(stop) => stop.cancelled().await,
                None => pending().await,
            }
        };
        let value = tokio::select! {
            biased;
            _ = stop => return Err(Error::Cancelled),
            _ = tokio::time::sleep_until(deadline) => return Err(Error::Timeout),
            result = wait => result?,
        };
        self.check()?;
        Ok(value)
    }
}
