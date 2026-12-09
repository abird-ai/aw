//! Explicit human/host handoff. Neither a source checkpoint nor an Agent grant.
use super::{
    git_error, hash_part, head, is_digest, is_oid, repository_stamps,
    restore::{
        check_fresh, check_linked_target, checkout_index, parent_stamp, register_empty_worktree,
        require_empty_checkout, require_lock_absent, validate_linked_worktree,
    },
    tree::{verify_restored, HandoffTrees, PrivateIndexes},
    verify_commit_tree,
};
use crate::{ChangeGroup, RepoPath, Repository, Review};
use aw_agent_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Bounded, non-authorizing evidence of the original reviewed handoff.
/// The host retains this alongside independently approved source and
/// destination locators before effect. No file contents or paths to
/// unapproved roots are stored here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorktreeHandoffDescriptor {
    version: u8,
    identity: String,
    base: String,
    staged: String,
    working: String,
    selected: Vec<RepoPath>,
}

impl WorktreeHandoffDescriptor {
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// Validate retained evidence without probing any filesystem location.
    pub fn validate(&self) -> Result<()> {
        if self.version != 1
            || !is_digest(&self.identity)
            || !is_oid(&self.base)
            || !is_digest(&self.staged)
            || !is_digest(&self.working)
        {
            return Err(Error::Denied("invalid Git handoff descriptor"));
        }
        validate_selection(&self.selected)
    }

    fn identity_at(&self, origin: &Repository, target: &Path) -> Result<String> {
        let (_, origin) = repository_stamps(origin)?;
        let parent = parent_stamp(target)?;
        let mut hash = Sha256::new();
        hash.update(b"aw-git-handoff-reviewed-v1\0");
        for part in [
            origin.as_bytes(),
            target.as_os_str().as_encoded_bytes(),
            parent.as_bytes(),
            self.base.as_bytes(),
            self.staged.as_bytes(),
            self.working.as_bytes(),
        ] {
            hash_part(&mut hash, part);
        }
        for path in &self.selected {
            hash_part(&mut hash, path.bytes());
        }
        Ok(format!("{:x}", hash.finalize()))
    }

    pub(super) fn require_location(&self, origin: &Repository, target: &Path) -> Result<()> {
        self.validate()?;
        if self.identity_at(origin, target)? != self.identity {
            return Err(Error::Conflict(
                "Git handoff descriptor differs from approved locations",
            ));
        }
        Ok(())
    }

    fn require_trees(&self, trees: &HandoffTrees) -> Result<()> {
        if trees.base != self.base
            || trees.staged.fingerprint() != self.staged
            || trees.working.fingerprint() != self.working
        {
            return Err(Error::Conflict("Git handoff source changed; review again"));
        }
        Ok(())
    }

    pub(super) fn from_trees(
        origin: &Repository,
        target: &Path,
        selected: Vec<RepoPath>,
        trees: &HandoffTrees,
    ) -> Result<Self> {
        validate_selection(&selected)?;
        let mut descriptor = Self {
            version: 1,
            identity: String::new(),
            base: trees.base.clone(),
            staged: trees.staged.fingerprint(),
            working: trees.working.fingerprint(),
            selected,
        };
        descriptor.identity = descriptor.identity_at(origin, target)?;
        Ok(descriptor)
    }

    fn marker(&self) -> String {
        format!("aw-handoff-v1:{}", self.identity)
    }

    fn linked_checkout(
        &self,
        origin: &Repository,
        target: &Path,
        marker: &str,
    ) -> Result<Repository> {
        self.require_location(origin, target)?;
        linked_checkout(origin, target, &self.base, marker)
    }

    pub(super) fn verify_checkout(
        &self,
        origin: &Repository,
        child: &Repository,
        target: &Path,
        trees: &HandoffTrees,
        operation: &str,
        marker: &str,
    ) -> Result<()> {
        PrivateIndexes::require_absent(child, operation)?;
        verify_restored(child, &trees.staged, &trees.working)?;
        self.require_location(origin, target)?;
        validate_linked_worktree(origin, child, target, &self.base, marker)
    }

    /// Read-only cold recovery under fresh independent physical authority.
    /// A retained descriptor cannot authorize access or create a checkout.
    /// Inspect the exact operation-marked child, not the current source.
    /// Missing, partial, modified or mismatched materialization is an error,
    /// never a reason to retry or remove the destination.
    pub fn inspect(&self, origin: &Repository, target: &Path) -> Result<Repository> {
        let marker = self.marker();
        let child = self.linked_checkout(origin, target, &marker)?;
        let trees = HandoffTrees::read(&child, &self.selected, false)?;
        self.require_trees(&trees)?;
        self.verify_checkout(origin, &child, target, &trees, &self.identity, &marker)?;
        Ok(child)
    }
}

pub(super) fn linked_checkout(
    origin: &Repository,
    target: &Path,
    base: &str,
    marker: &str,
) -> Result<Repository> {
    check_linked_target(target)?;
    let child = Repository::discover(origin.git(), target).map_err(git_error)?;
    validate_linked_worktree(origin, &child, target, base, marker)?;
    Ok(child)
}

pub(super) fn validate_selection(selected: &[RepoPath]) -> Result<()> {
    // Bound the persisted recipe and its literal path-byte representation.
    if selected.len() > crate::MAX_ROWS {
        return Err(Error::Limit("too many selected Git paths"));
    }
    let mut remaining = crate::MAX_WIRE_BYTES / 8;
    for path in selected {
        RepoPath::validate_bytes(path.bytes()).map_err(git_error)?;
        remaining = remaining
            .checked_sub(path.bytes().len())
            .ok_or(Error::Limit("Git handoff selected paths exceed bound"))?;
    }
    if selected.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Denied(
            "Git handoff paths must be distinct and ordered",
        ));
    }
    Ok(())
}

/// Live first-attempt plan. Caller excludes source, destination and Git
/// administration writers through review, execution and publication.
/// Retain the descriptor before execution; recovery is inspection-only.
pub struct WorktreeHandoff {
    origin: Repository,
    target: PathBuf,
    descriptor: WorktreeHandoffDescriptor,
}

impl WorktreeHandoff {
    /// Read-only planning; no index, object, ref, or checkout is written.
    pub fn plan(origin: &Repository, target: &Path, selected: &[RepoPath]) -> Result<Self> {
        if selected.len() > crate::MAX_ROWS {
            return Err(Error::Limit("too many selected Git paths"));
        }
        parent_stamp(target)?;
        check_fresh(origin, target)?;
        let mut selected = selected.to_vec();
        selected.sort_unstable();
        validate_selection(&selected)?;
        let trees = HandoffTrees::read(origin, &selected, false)?;
        verify_commit_tree(origin, &trees.base)?;
        let descriptor = WorktreeHandoffDescriptor::from_trees(origin, target, selected, &trees)?;
        Ok(Self {
            origin: origin.clone(),
            target: target.to_owned(),
            descriptor,
        })
    }

    pub fn descriptor(&self) -> &WorktreeHandoffDescriptor {
        &self.descriptor
    }

    pub fn identity(&self) -> &str {
        self.descriptor.identity()
    }

    pub fn base(&self) -> &str {
        &self.descriptor.base
    }

    pub(super) fn require_origin(&self, origin: &Repository, target: &Path) -> Result<()> {
        if self.origin.git() != origin.git() || self.target != target {
            return Err(Error::Denied(
                "reviewed handoff differs from approved Git execution",
            ));
        }
        self.descriptor.require_location(origin, target)
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    pub fn selected_untracked(&self) -> &[RepoPath] {
        &self.descriptor.selected
    }

    pub fn staged_fingerprint(&self) -> String {
        self.descriptor.staged.clone()
    }

    pub fn working_fingerprint(&self) -> String {
        self.descriptor.working.clone()
    }

    pub(super) fn observe(&self, write: bool) -> Result<HandoffTrees> {
        let trees = HandoffTrees::read(&self.origin, self.selected_untracked(), write)?;
        self.descriptor.require_trees(&trees)?;
        Ok(trees)
    }

    /// Existing Git Review projections, restricted to the exact planned
    /// changes. No repeated whole-repository status scan per path.
    /// Recheck both trees after collecting the bounded set of patches.
    pub fn reviews(&self) -> Result<Vec<Review>> {
        self.descriptor
            .require_location(&self.origin, &self.target)?;
        let trees = self.observe(false)?;
        let status = self.origin.status_with_renames(false).map_err(git_error)?;
        if status.head.as_deref() != Some(self.base()) {
            return Err(Error::Conflict("Git handoff base changed"));
        }
        let changes: Vec<_> = status
            .changes
            .iter()
            .filter(|change| {
                change.group != ChangeGroup::Untracked
                    || self
                        .selected_untracked()
                        .binary_search(&change.path)
                        .is_ok()
            })
            .collect();
        let expected = trees.changed_paths();
        let actual: BTreeSet<_> = changes
            .iter()
            .map(|change| (change.group, &change.path))
            .collect();
        if actual != expected || actual.len() != changes.len() {
            return Err(Error::Conflict(
                "Git Review does not cover the observed handoff trees",
            ));
        }
        let mut remaining = crate::MAX_PATCH_BYTES;
        let mut reviews = Vec::with_capacity(changes.len());
        for change in changes {
            let review = self
                .origin
                .review_change(change, status.head.clone())
                .map_err(git_error)?;
            if review.patch().is_empty() {
                return Err(Error::Conflict("Git handoff diff changed during review"));
            }
            remaining = remaining
                .checked_sub(review.patch().len())
                .ok_or(Error::Limit("Git handoff review exceeds patch budget"))?;
            reviews.push(review);
        }
        self.observe(false)?;
        self.descriptor
            .require_location(&self.origin, &self.target)?;
        Ok(reviews)
    }

    /// Materialize only the approved trees, never the original checkout.
    pub fn execute(&self) -> Result<Repository> {
        self.execute_marked(self.identity(), &self.descriptor.marker())
    }

    pub(super) fn execute_marked(&self, operation: &str, marker: &str) -> Result<Repository> {
        let descriptor = &self.descriptor;
        descriptor.require_location(&self.origin, &self.target)?;
        check_fresh(&self.origin, &self.target)?;
        require_lock_absent(&self.origin, marker)?;
        self.observe(false)?;
        verify_commit_tree(&self.origin, self.base())?;
        // Persist approved blobs and retain that exact observation.
        let trees = self.observe(true)?;
        descriptor.require_location(&self.origin, &self.target)?;
        check_fresh(&self.origin, &self.target)?;
        if head(&self.origin)? != self.base() {
            return Err(Error::Conflict("Git handoff base changed"));
        }
        register_empty_worktree(&self.origin, &self.target, self.base(), marker)?;
        let child = descriptor.linked_checkout(&self.origin, &self.target, marker)?;
        let index = require_empty_checkout(&child)?;
        trees
            .staged
            .write_index(&child, &trees.base, &trees.base_tree, &index)?;
        if trees.working == trees.staged {
            checkout_index(&child, &index)?;
        } else {
            let private = PrivateIndexes::create(&child, operation)?;
            let working_index = private.index(1);
            trees
                .working
                .write_index(&child, &trees.base, &trees.base_tree, &working_index)?;
            checkout_index(&child, &working_index)?;
            private.finish()?;
        }
        descriptor.verify_checkout(
            &self.origin,
            &child,
            &self.target,
            &trees,
            operation,
            marker,
        )?;
        Ok(child)
    }

    pub fn inspect(&self) -> Result<Repository> {
        self.descriptor.inspect(&self.origin, &self.target)
    }
}
