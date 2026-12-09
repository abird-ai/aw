//! Reviewed source derivation uses the ordinary Sandbox construction receipt.
//! The durable recipe contains the handoff digest, not a second tree archive.
use super::{
    access_name, binding_for_repo, descriptor_field,
    handoff::{linked_checkout, WorktreeHandoff, WorktreeHandoffDescriptor},
    is_digest, is_oid, key, materialization_parts, parse_access, parse_policy, policy_name,
    prepare_operation,
    restore::{
        check_fresh, lock_reason, parent_stamp, remove_verified_worktree, require_released_at,
    },
    tree::HandoffTrees,
    GitRestoreLocation, GitSourceDriver, BINDING_SCHEMA, REVIEWED_DERIVE_RECOVERY_SCHEMA,
};
use crate::Repository;
use aw_agent_core::{
    Error, ExternalEvidence, PreparedSourceOperation, RecoveryField, RecoveryFieldKind,
    RecoveryInspection, Result, SourceBinding, SourceName, SourceOperationKind,
};
use std::{fs, path::PathBuf};

pub(super) fn is_reviewed(prepared: &PreparedSourceOperation) -> bool {
    prepared.operation == SourceOperationKind::Derive
        && prepared.descriptor.recovery_schema == REVIEWED_DERIVE_RECOVERY_SCHEMA
}

pub(super) struct ReviewedDerivePlan {
    origin: SourceBinding,
    target: PathBuf,
    parent: String,
    base: String,
    review: String,
}

impl ReviewedDerivePlan {
    fn prepare(&self, prepare_id: &str) -> Result<PreparedSourceOperation> {
        use RecoveryFieldKind::{Digest, Id, Reference, Version};
        materialization_parts(&self.origin)?;
        let target = self
            .target
            .to_str()
            .filter(|_| self.target.is_absolute())
            .ok_or(Error::Denied(
                "reviewed Git derivation requires an absolute UTF-8 target",
            ))?;
        if !is_oid(&self.base) || !is_digest(&self.review) || !is_digest(&self.parent) {
            return Err(Error::Denied("invalid reviewed Git derivation identity"));
        }
        let mut candidate = self.origin.clone();
        candidate.materialization = format!("{}:{target}", self.parent);
        materialization_parts(&candidate)?;
        let fields = [
            ("name", Id, self.origin.name.as_str()),
            ("source", Reference, self.origin.source_ref.as_str()),
            (
                "materialization",
                Reference,
                self.origin.materialization.as_str(),
            ),
            ("access", Id, access_name(self.origin.access)),
            (
                "checkpoint_policy",
                Id,
                policy_name(self.origin.checkpoint_policy),
            ),
            ("target", Reference, target),
            ("parent", Digest, &self.parent),
            ("base", Version, &self.base),
            ("review", Digest, &self.review),
        ]
        .into_iter()
        .map(|(name, kind, value)| RecoveryField::new(name, kind, value))
        .collect::<Result<Vec<_>>>()?;
        prepare_operation(
            SourceOperationKind::Derive,
            REVIEWED_DERIVE_RECOVERY_SCHEMA,
            b"aw-git-reviewed-derive-v1\0",
            prepare_id,
            fields,
        )
    }

    pub(super) fn decode(prepared: &PreparedSourceOperation) -> Result<Self> {
        prepared.validate()?;
        let d = &prepared.descriptor;
        if !is_reviewed(prepared) || d.driver != key() {
            return Err(Error::Denied("incompatible reviewed Git derivation"));
        }
        let field = |name| descriptor_field(d, name);
        let plan = Self {
            origin: SourceBinding {
                name: SourceName::new(field("name")?)?,
                driver: key(),
                binding_schema: BINDING_SCHEMA,
                source_ref: field("source")?.into(),
                materialization: field("materialization")?.into(),
                access: parse_access(field("access")?)?,
                checkpoint_policy: parse_policy(field("checkpoint_policy")?)?,
            },
            target: PathBuf::from(field("target")?),
            parent: field("parent")?.into(),
            base: field("base")?.into(),
            review: field("review")?.into(),
        };
        if plan.prepare(&d.prepare_id)? != *prepared {
            return Err(Error::Conflict(
                "reviewed Git derivation descriptor changed",
            ));
        }
        Ok(plan)
    }

    pub(super) fn require_input(&self, binding: &SourceBinding) -> Result<()> {
        if &self.origin != binding {
            return Err(Error::Conflict(
                "reviewed Git derivation differs from original parent",
            ));
        }
        Ok(())
    }

    pub(super) fn require_binding(&self, binding: &SourceBinding) -> Result<()> {
        let (_, path) = materialization_parts(binding)?;
        let mut expected = self.origin.clone();
        expected
            .materialization
            .clone_from(&binding.materialization);
        if path != self.target || expected != *binding {
            return Err(Error::Conflict(
                "reviewed Git derivation differs from original child",
            ));
        }
        Ok(())
    }

    fn check_parent(&self) -> Result<()> {
        if parent_stamp(&self.target)? != self.parent {
            return Err(Error::Conflict("reviewed Git destination parent changed"));
        }
        Ok(())
    }

    pub(super) fn verify_location(
        &self,
        driver: &GitSourceDriver,
        location: &GitRestoreLocation,
    ) -> Result<()> {
        let (_, origin) = materialization_parts(&self.origin)?;
        if location.name != self.origin.name
            || location.repository != origin
            || location.target != self.target
        {
            return Err(Error::Denied(
                "reviewed Git derivation differs from approved locations",
            ));
        }
        location.check_directories()?;
        self.check_parent()?;
        driver.verify_materialization(
            &self.origin,
            &location.repository,
            location.repository_identity,
        )?;
        Ok(())
    }

    pub(super) fn repository(&self, driver: &GitSourceDriver) -> Result<Repository> {
        self.check_parent()?;
        let repo = driver.binding_repository(&self.origin)?;
        repo.guard_managed_checkout().map_err(super::git_error)?;
        Ok(repo)
    }

    pub(super) fn target(&self) -> &std::path::Path {
        &self.target
    }

    fn binding(&self, child: &Repository) -> Result<SourceBinding> {
        let binding = binding_for_repo(
            child,
            self.origin.name.clone(),
            self.origin.access,
            self.origin.checkpoint_policy,
        )?;
        self.require_binding(&binding)?;
        Ok(binding)
    }

    fn inspect_checkout(
        &self,
        origin: &Repository,
        prepared: &PreparedSourceOperation,
    ) -> Result<Repository> {
        let marker = lock_reason(prepared);
        let child = linked_checkout(origin, &self.target, &self.base, &marker)?;
        let (trees, selected) = HandoffTrees::read_materialized(&child)?;
        let descriptor =
            WorktreeHandoffDescriptor::from_trees(origin, &self.target, selected, &trees)?;
        if descriptor.identity() != self.review {
            return Err(Error::Conflict(
                "Git child differs from the original reviewed handoff",
            ));
        }
        descriptor.verify_checkout(
            origin,
            &child,
            &self.target,
            &trees,
            &prepared.descriptor.prepared_identity,
            &marker,
        )?;
        Ok(child)
    }

    pub(super) fn inspect(
        &self,
        driver: &GitSourceDriver,
        prepared: &PreparedSourceOperation,
    ) -> Result<RecoveryInspection<SourceBinding>> {
        let result = (|| {
            let origin = self.repository(driver)?;
            self.binding(&self.inspect_checkout(&origin, prepared)?)
        })();
        let Ok(binding) = result else {
            return Ok(RecoveryInspection::Unknown);
        };
        let evidence = ExternalEvidence::held_fence(
            "aw_local_git_restore",
            &prepared.descriptor.prepared_identity,
        )?;
        RecoveryInspection::completed(binding, evidence)
    }

    pub(super) fn revalidate(
        &self,
        driver: &GitSourceDriver,
        prepared: &PreparedSourceOperation,
        binding: &SourceBinding,
    ) -> Result<()> {
        self.releasable(driver, prepared, binding).map(|_| ())
    }

    // Exact current child identity and contents, shared by publication and
    // replacement preflight. This check alone grants no removal authority.
    pub(super) fn releasable(
        &self,
        driver: &GitSourceDriver,
        prepared: &PreparedSourceOperation,
        binding: &SourceBinding,
    ) -> Result<Repository> {
        self.require_binding(binding)?;
        let origin = self.repository(driver)?;
        let child = self.inspect_checkout(&origin, prepared)?;
        if self.binding(&child)? != *binding {
            return Err(Error::Conflict("reviewed Git child binding changed"));
        }
        Ok(child)
    }

    pub(super) fn release(
        &self,
        driver: &GitSourceDriver,
        prepared: &PreparedSourceOperation,
        published: Option<&SourceBinding>,
    ) -> Result<()> {
        if let Some(binding) = published {
            self.require_binding(binding)?;
        }
        let origin = self.repository(driver)?;
        match fs::symlink_metadata(&self.target) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return require_released_at(&origin, &self.target, &self.parent, prepared);
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        // Only the exact complete child is removable. Partial or changed
        // materialization stays unresolved for independent reconciliation.
        let child = self.inspect_checkout(&origin, prepared)?;
        if let Some(binding) = published {
            if self.binding(&child)? != *binding {
                return Err(Error::Conflict("reviewed Git retirement binding changed"));
            }
        }
        remove_verified_worktree(&origin, &child, &self.target, &self.parent, prepared)
    }
}

impl GitSourceDriver {
    /// Prepare the exact host-reviewed parent derivation. The Store retains
    /// this recipe under its existing construction identity before effect.
    pub fn plan_reviewed_derive_approved(
        &self,
        location: &GitRestoreLocation,
        binding: &SourceBinding,
        prepare_id: &str,
        review: &WorktreeHandoff,
    ) -> Result<PreparedSourceOperation> {
        location.check_directories()?;
        if location.name != binding.name {
            return Err(Error::Denied("reviewed Git approval names another source"));
        }
        let origin = self.verify_materialization(
            binding,
            &location.repository,
            location.repository_identity,
        )?;
        review.require_origin(&origin, &location.target)?;
        review.observe(false)?;
        check_fresh(&origin, &location.target)?;
        ReviewedDerivePlan {
            origin: binding.clone(),
            target: location.target.clone(),
            parent: parent_stamp(&location.target)?,
            base: review.base().into(),
            review: review.identity().into(),
        }
        .prepare(prepare_id)
    }

    /// First-attempt-only execution. A retained recipe is insufficient: the
    /// original live reviewed plan must still be present. Caller holds the
    /// Prepared source barrier and independent physical fence.
    pub fn execute_reviewed_derive(
        &self,
        prepared: &PreparedSourceOperation,
        review: &WorktreeHandoff,
    ) -> Result<SourceBinding> {
        let plan = ReviewedDerivePlan::decode(prepared)?;
        let origin = plan.repository(self)?;
        review.require_origin(&origin, &plan.target)?;
        if review.identity() != plan.review || review.base() != plan.base {
            return Err(Error::Conflict(
                "review differs from original Prepared Git derivation",
            ));
        }
        let child = review.execute_marked(
            &prepared.descriptor.prepared_identity,
            &lock_reason(prepared),
        )?;
        plan.binding(&child)
    }
}
