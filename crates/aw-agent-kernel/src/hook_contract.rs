//! In-flight Agent stages and two hook verbs, shared by hosted and alloc ports.
use super::message::Class;
use core::marker::PhantomData;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    Turn,
    Step,
    Input,
    Context,
    Tool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    Observe,
    Transform,
    Gate,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidCapability,
    StaleContinuation,
    Depth,
    Timeout,
    Cancelled,
    Denied,
    InvalidMessage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Continuation {
    pub owner: super::actor::ActorKey,
    pub id: core::num::NonZeroU64,
    pub generation: core::num::NonZeroU64,
    pub envelope_revision: core::num::NonZeroU64,
}
/// Next(Some(m)) can observe/edit/replace; Next(None) consumes. Defer parks and
/// resumes exactly once via the bounded Runtime. No third branch/decision verb.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookFlow<M> {
    Next(Option<M>),
    Defer(Continuation),
}
pub type HookOutcome<M> = core::result::Result<HookFlow<M>, Error>;

/// Runtime intercepts addressed Messages, not Agent stages. Notifications
/// are factual; hook continuations never enter through Message admission.
pub fn authorize_message(class: Class, capability: Capability) -> Result<(), Error> {
    match class {
        Class::Input | Class::Control => Ok(()),
        Class::Notify if capability == Capability::Observe => Ok(()),
        Class::Notify | Class::Hook => Err(Error::InvalidCapability),
    }
}
/// Lifetime marker for a typed stage projection; no callbacks stored in core.
pub struct StageView<'a, M> {
    pub stage: Stage,
    pub message: &'a M,
    _borrow: PhantomData<&'a M>,
}
impl<'a, M> StageView<'a, M> {
    pub fn new(stage: Stage, message: &'a M) -> Self {
        Self {
            stage,
            message,
            _borrow: PhantomData,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notifications_are_observe_only_and_hook_injection_is_forbidden() {
        assert!(authorize_message(Class::Input, Capability::Transform).is_ok());
        assert!(authorize_message(Class::Control, Capability::Gate).is_ok());
        assert!(authorize_message(Class::Notify, Capability::Observe).is_ok());
        assert!(authorize_message(Class::Notify, Capability::Transform).is_err());
        assert!(authorize_message(Class::Notify, Capability::Gate).is_err());
        assert!(authorize_message(Class::Hook, Capability::Observe).is_err());
        let m = "text";
        assert_eq!(StageView::new(Stage::Input, &m).message, &m);
        let next: HookFlow<&str> = HookFlow::Next(None);
        assert_eq!(next, HookFlow::Next(None));
    }
}
