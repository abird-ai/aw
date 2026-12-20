//! Native discovery and logical resource lifecycle. No source activation or grants.

use super::{check_view, read_typed_view, CallContext, Sandboxes, ScopedCall, Service};
pub use super::{TextViews, WithView, WithViews};
pub use aw_agent_core::SourceCoverage;
use aw_agent_core::{AsyncView, Error, ExtensionRegistry, Result, ViewHandle};
pub use aw_control::PrincipalRef;
pub use aw_store::{
    CheckpointDeleteOutcome, CheckpointMetadata, DomainPrincipalInfo, DomainSummary,
    PrincipalGroupInfo, PrincipalGroupSummary, ProjectSummary, SandboxMetadata, SourceDescription,
};
use aw_store::{MetadataCaller, SessionStore};

/// Borrows the trusted request window, never a live transaction or cached authority.
#[derive(Clone, Copy)]
pub struct Metadata<'a> {
    store: &'a SessionStore,
    call: ScopedCall<'a>,
}

fn read_metadata_views<T: Send + Sync + 'static>(
    call: ScopedCall<'_>,
    core: T,
    views: TextViews<'_, T>,
    require_view: impl Fn(MetadataCaller<'_>, &T) -> Result<()>,
) -> Result<WithViews<T>> {
    views.read_from_guarded(
        core,
        |item| Some(item),
        |item| check_view(call, || require_view(call.origin.metadata_caller(), item)),
    )
}

impl<'a> CallContext<'a> {
    fn logical_writer_epoch(&self) -> Result<u64> {
        self.state_writer_epoch
            .filter(|epoch| *epoch != 0)
            .ok_or(Error::Denied(
                "logical mutation requires the bound Actor writer epoch",
            ))
    }

    fn logical_caller(&self) -> Result<aw_store::SourceCaller<'a>> {
        Ok(aw_store::SourceCaller::bound(
            self.caller,
            self.current_project_ref,
            self.logical_writer_epoch()?,
        ))
    }

    fn project_scope(&self) -> aw_store::ProjectScope<'a> {
        aw_store::ProjectScope::bound(self.current_project_ref, self.current_agent_ref)
    }

    /// For trusted Store adapters that need the original snapshot (e.g. an
    /// independent source approval). Not a request admission or a grant.
    pub fn metadata_caller(&self) -> MetadataCaller<'a> {
        MetadataCaller::bound(self.caller, self.current_agent_ref)
    }
}

impl Service {
    pub fn checkpoints(&self) -> Checkpoints<'_> {
        Checkpoints { store: &self.store }
    }

    /// Bind without charging. Every operation admits one read and rechecks origin View.
    pub fn metadata<'a>(&'a self, context: impl Into<ScopedCall<'a>>) -> Metadata<'a> {
        Metadata {
            store: &self.store,
            call: context.into(),
        }
    }
}

impl Metadata<'_> {
    fn read<T>(&self, read: impl FnOnce(MetadataCaller<'_>) -> Result<T>) -> Result<T> {
        self.call.read(|origin| read(origin.metadata_caller()))
    }

    // CallContext validated the original Project. The Store checks the complete handle.
    fn domain_handle<'a>(&'a self, domain: Option<&'a str>) -> Result<&'a str> {
        domain
            .or_else(|| {
                self.call
                    .origin
                    .current_project_ref
                    .split_once("/i:")
                    .map(|(domain, _)| domain)
            })
            .and_then(|reference| reference.strip_prefix("/d:"))
            .ok_or(Error::Denied("invalid canonical Domain ref"))
    }

    pub fn domain_list(&self, after: Option<&str>, limit: usize) -> Result<Vec<DomainSummary>> {
        self.read(|caller| self.store.domain_list(caller, after, limit))
    }

    pub fn domain_get(&self, reference: &str) -> Result<DomainSummary> {
        self.read(|caller| self.store.domain_get(caller, reference))
    }

    /// One admission. Release only the authorized snapshot, after Store unlock.
    pub fn domain_with_views(
        &self,
        reference: &str,
        views: TextViews<'_, DomainSummary>,
    ) -> Result<WithViews<DomainSummary>> {
        read_metadata_views(
            self.call,
            self.domain_get(reference)?,
            views,
            |caller, item| {
                self.store
                    .require_domain_metadata_view(caller, &item.canonical_ref)
            },
        )
    }

    /// Active metadata in the selected /d: Domain, defaulting to the origin Domain.
    pub fn principal_list(
        &self,
        domain: Option<&str>,
        after: Option<&PrincipalRef>,
        limit: usize,
    ) -> Result<Vec<DomainPrincipalInfo>> {
        self.read(|caller| {
            self.store
                .principal_list(caller, self.domain_handle(domain)?, after, limit)
        })
    }

    pub fn principal_get(&self, reference: &PrincipalRef) -> Result<DomainPrincipalInfo> {
        self.read(|caller| self.store.principal_get(caller, reference))
    }

    /// One admission. Release only the authorized metadata, not a roster, after Store unlock.
    pub fn principal_with_views(
        &self,
        reference: &PrincipalRef,
        views: TextViews<'_, DomainPrincipalInfo>,
    ) -> Result<WithViews<DomainPrincipalInfo>> {
        read_metadata_views(
            self.call,
            self.principal_get(reference)?,
            views,
            |caller, _| {
                self.store
                    .require_principal_metadata_view(caller, reference)
            },
        )
    }

    /// Only manageable groups, without rosters. Defaults to the origin Domain.
    pub fn group_list(
        &self,
        domain: Option<&str>,
        after: Option<&PrincipalRef>,
        limit: usize,
    ) -> Result<Vec<PrincipalGroupSummary>> {
        self.read(|caller| {
            self.store
                .group_list(caller, self.domain_handle(domain)?, after, limit)
        })
    }

    pub fn group_get(&self, reference: &PrincipalRef) -> Result<PrincipalGroupInfo> {
        self.read(|caller| self.store.group_get(caller, reference))
    }

    /// The caller's own namespaces, optionally narrowed to one exact Principal.
    pub fn project_list(
        &self,
        principal: Option<&PrincipalRef>,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ProjectSummary>> {
        self.read(|caller| self.store.project_list_for(caller, principal, after, limit))
    }

    pub fn project_get(&self, reference: &str) -> Result<ProjectSummary> {
        self.read(|caller| self.store.project_get(caller, reference))
    }

    /// One admission. Release only the authorized snapshot, after Store unlock.
    pub fn project_with_views(
        &self,
        reference: &str,
        views: TextViews<'_, ProjectSummary>,
    ) -> Result<WithViews<ProjectSummary>> {
        read_metadata_views(
            self.call,
            self.project_get(reference)?,
            views,
            |caller, item| {
                self.store
                    .require_project_metadata_view(caller, &item.canonical_ref)
            },
        )
    }
}

impl Sandboxes<'_> {
    /// Submit an authenticated close or recover its current, count-only
    /// tombstone. None means a prior invocation with disclosure withheld.
    /// No force-close, retention cleanup or source release.
    pub fn close_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &aw_control::SandboxRef,
        expected_rev: Option<u64>,
    ) -> Result<Option<SandboxMetadata>> {
        let origin = context.into().enter()?.origin;
        Ok(self
            .store
            .sandbox_close_host(
                origin.logical_caller()?,
                origin.project_scope(),
                reference.as_str(),
                expected_rev,
                request_id,
            )?
            .map(|snapshot| snapshot.metadata(false)))
    }

    /// The bound Project's exact logical Sandbox, with named public bindings.
    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &aw_control::SandboxRef,
    ) -> Result<SandboxMetadata> {
        context.into().read(|origin| {
            Ok(self
                .store
                .sandbox_get(origin.metadata_caller(), reference.as_str())?
                .metadata(true))
        })
    }

    pub fn get_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &aw_control::SandboxRef,
        views: TextViews<'_, SandboxMetadata>,
    ) -> Result<WithViews<SandboxMetadata>> {
        let call = context.into();
        read_metadata_views(
            call,
            self.get(call, reference)?,
            views,
            |caller, sandbox| {
                self.store
                    .require_sandbox_metadata_view(caller, &sandbox.canonical_ref)
            },
        )
    }

    /// Include one approved native View over the redacted Sandbox snapshot.
    pub async fn get_with_view<'c, V: AsyncView<Resource = SandboxMetadata>>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &aw_control::SandboxRef,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<SandboxMetadata, V::Output>> {
        let call = context.into().enter()?;
        read_typed_view(
            call,
            self.get(call, reference)?,
            registry,
            approved,
            name,
            query,
            |sandbox| {
                self.store.require_sandbox_metadata_view(
                    call.origin.metadata_caller(),
                    &sandbox.canonical_ref,
                )
            },
        )
        .await
    }
}

/// Immutable history boundaries, not source disclosure or restore authority.
#[derive(Clone, Copy)]
pub struct Checkpoints<'a> {
    store: &'a SessionStore,
}

impl Checkpoints<'_> {
    /// Host-admitted checkpoint creation only. Supply the authenticated
    /// envelope ID and literal selector (including `.`). Auto requires no
    /// required bindings on fresh admission. Never performs source capture.
    pub fn create_history_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        coverage: SourceCoverage,
        note: Option<&str>,
    ) -> Result<CheckpointMetadata> {
        let origin = context.into().enter()?.origin;
        let snapshot = self.store.checkpoint_create_history_host(
            origin.logical_caller()?,
            aw_store::CheckpointCreateScope {
                current_agent_ref: origin.current_agent_ref,
                current_project_ref: origin.current_project_ref,
            },
            reference,
            note,
            request_id,
            coverage,
        )?;
        Ok(snapshot.metadata())
    }

    /// Logical retirement under source Manage, not a retention release.
    pub fn delete_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        id: &str,
    ) -> Result<CheckpointDeleteOutcome> {
        let origin = context.into().enter()?.origin;
        self.store.checkpoint_delete_host_with_epoch(
            origin.caller,
            origin.project_scope(),
            id,
            request_id,
            Some(origin.logical_writer_epoch()?),
        )
    }

    /// Live checkpoints of one Agent in the bound Project. On a full page,
    /// pass the last ID as `after`, even if it has since been retired.
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CheckpointMetadata>> {
        context.into().read(|origin| {
            if !(1..=64).contains(&limit) {
                return Err(Error::Limit("checkpoint list limit must be 1..64"));
            }
            let snapshots = self.store.checkpoint_list_metadata(
                origin.metadata_caller(),
                origin.resolve_agent(reference)?,
                after,
                limit,
            )?;
            Ok(snapshots
                .into_iter()
                .map(|snapshot| snapshot.metadata())
                .collect())
        })
    }

    /// A retired ID can still identify an authorized tombstone.
    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        id: &str,
    ) -> Result<CheckpointMetadata> {
        context.into().read(|origin| {
            Ok(self
                .store
                .checkpoint_get_metadata(origin.metadata_caller(), id)?
                .metadata())
        })
    }

    pub fn get_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        id: &str,
        views: TextViews<'_, CheckpointMetadata>,
    ) -> Result<WithViews<CheckpointMetadata>> {
        let call = context.into();
        read_metadata_views(call, self.get(call, id)?, views, |caller, checkpoint| {
            self.store
                .require_checkpoint_metadata_view(caller, checkpoint)
        })
    }

    /// Include one approved native View over the redacted Checkpoint snapshot.
    /// Retirement during presentation withholds the original live result.
    pub async fn get_with_view<'c, V: AsyncView<Resource = CheckpointMetadata>>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        id: &str,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<CheckpointMetadata, V::Output>> {
        let call = context.into().enter()?;
        read_typed_view(
            call,
            self.get(call, id)?,
            registry,
            approved,
            name,
            query,
            |checkpoint| {
                self.store
                    .require_checkpoint_metadata_view(call.origin.metadata_caller(), checkpoint)
            },
        )
        .await
    }
}
