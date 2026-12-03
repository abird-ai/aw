//! Private staged definition-registry publication primitive.
//!
//! A leaf builds and validates one complete successor against an immutable base,
//! then CAS-publishes that already-built snapshot. The first consumer is
//! EventTypeRegistry; later leaf registries reuse this exact owner.

use crate::{publication, Error, Result};
use std::{
    any::Any,
    sync::{Arc, Mutex},
};

/// Shared native implementation custody for typed definition leaves.
/// Type erasure is confined to registration/lookup; callers get Arc<T>.
#[derive(Clone)]
pub(crate) struct NativeDefinition(Arc<Mutex<Arc<dyn Any + Send + Sync>>>);

impl NativeDefinition {
    pub(crate) fn new<T: Send + Sync + 'static>(value: T) -> Self {
        Self::from_arc(Arc::new(value))
    }

    /// Preserve a native owner's existing allocation and its Arc/Weak custody.
    pub(crate) fn from_arc<T: Send + Sync + 'static>(value: Arc<T>) -> Self {
        Self(Arc::new(Mutex::new(value)))
    }

    pub(crate) fn get<T: Send + Sync + 'static>(&self) -> Result<Arc<T>> {
        self.0
            .lock()
            .map_err(|_| Error::Storage("native definition poisoned"))?
            .clone()
            .downcast::<T>()
            .map_err(|_| Error::Denied("native definition implementation type changed"))
    }

    /// Immutable published snapshots share a single implementation owner.
    /// Exact Arc uniqueness also excludes outstanding Weak references,
    /// which could otherwise resurrect a user during retirement. No lock
    /// is held during the actual driver/provider invocation.
    pub(crate) fn require_idle(&self) -> Result<()> {
        let mut implementation = self
            .0
            .lock()
            .map_err(|_| Error::Storage("native definition poisoned"))?;
        if Arc::get_mut(&mut *implementation).is_none() {
            return Err(Error::Conflict("native definition still has live users"));
        }
        Ok(())
    }
}

pub(crate) const MAX_REGISTRATION_COMPONENT_BYTES: usize = 48;

pub(crate) fn validate_extension_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_REGISTRATION_COMPONENT_BYTES
        || !value.is_ascii()
        || !value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
    {
        return Err(Error::Config(
            "ExtensionId requires a lowercase bounded slug".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_local_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_REGISTRATION_COMPONENT_BYTES
        || !value.is_ascii()
        || !value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(Error::Config(
            "local registration ID requires a lowercase bounded slug".into(),
        ));
    }
    Ok(())
}

pub(crate) struct StagedRegistry<T> {
    publisher: publication::Publisher<T>,
    readers: publication::ReaderFactory<T>,
}

pub(crate) struct RegistryStage<T, R> {
    base_revision: u64,
    next: T,
    result: R,
}

impl<T> StagedRegistry<T>
where
    T: Send + Sync + 'static,
{
    pub(crate) fn new(initial: T) -> Self {
        let (publisher, readers) = publication::channel(initial);
        Self { publisher, readers }
    }

    pub(crate) fn current(&self) -> Result<Arc<publication::Version<T>>> {
        self.publisher.current()
    }

    pub(crate) fn stage<R>(
        &self,
        expected_revision: Option<u64>,
        build: impl FnOnce(&T, u64) -> Result<(T, R)>,
        validate: impl FnOnce(&T) -> Result<()>,
    ) -> Result<RegistryStage<T, R>> {
        let current = self.publisher.current()?;
        if expected_revision.is_some_and(|expected| expected != current.generation) {
            return Err(Error::Conflict("stale registry revision"));
        }
        let next_revision = current
            .generation
            .checked_add(1)
            .ok_or(Error::Limit("registry revision exhausted"))?;
        let (next, result) = build(&current.value, next_revision)?;
        validate(&next)?;
        Ok(RegistryStage {
            base_revision: current.generation,
            next,
            result,
        })
    }

    pub(crate) fn publish<R>(&self, stage: RegistryStage<T, R>) -> Result<(u64, R)> {
        self.publish_stage(stage, false)
    }

    /// Release the publisher's old definition custody after an exclusive withdrawal.
    pub(crate) fn withdraw<R>(&mut self, stage: RegistryStage<T, R>) -> Result<(u64, R)> {
        self.publish_stage(stage, true)
    }

    fn publish_stage<R>(
        &self,
        stage: RegistryStage<T, R>,
        reclaim_stale: bool,
    ) -> Result<(u64, R)> {
        let RegistryStage {
            base_revision,
            next,
            result,
        } = stage;
        self.publisher
            .update_if(Some(base_revision), reclaim_stale, move |_| {
                Ok((next, result))
            })
            .map_err(|error| match error {
                Error::Conflict(_) => Error::Conflict("registry changed before staged publication"),
                other => other,
            })
    }

    pub(crate) fn reader_factory(&self) -> publication::ReaderFactory<T> {
        self.readers.clone()
    }
}
