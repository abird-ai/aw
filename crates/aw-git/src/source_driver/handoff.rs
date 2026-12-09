//! Explicit human/host handoff. Neither a source checkpoint nor an Agent grant.
use super::{
    git_error, hash_part, head,
    restore::{
        check_fresh, check_linked_target, checkout_index, parent_stamp, register_empty_worktree,
        require_empty_checkout, require_lock_absent, validate_linked_worktree,
    },
    tree::{verify_restored, HandoffTrees, PrivateIndexes},
    verify_commit_tree,
};
use crate::{RepoPath, Repository};
use aw_agent_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// One reviewed checkout handoff, bound to its original repository, exact
/// staged and working trees, selected untracked files and fresh destination.
///
/// The caller must exclude source, destination and Git-admin writers during
/// execution and inspection. Retaining this plan does not confer authority.
/// A failed creation must be inspected, not automatically retried or removed.
/// This in-memory plan is not a durable Actor operation or a SourceAnchor.
pub struct WorktreeHandoff {
    origin: Repository,
    target: PathBuf,
    parent: String,
    selected: Vec<RepoPath>,
    trees: HandoffTrees,
    identity: String,
}

impl WorktreeHandoff {
    /// Read-only planning; no index, object, ref, or checkout is written.
    pub fn plan(origin: &Repository, target: &Path, selected: &[RepoPath]) -> Result<Self> {
        let parent = parent_stamp(target)?;
        check_fresh(origin, target)?;
        if selected.len() > crate::MAX_ROWS {
            return Err(Error::Limit("too many selected Git paths"));
        }
        let mut selected = selected
            .iter()
            .map(|path| RepoPath::new(path.bytes().to_vec()).map_err(git_error))
            .collect::<Result<Vec<_>>>()?;
        selected.sort_unstable();
        if selected.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(Error::Denied("duplicate selected Git path"));
        }
        let trees = HandoffTrees::read(origin, &selected, false)?;
        verify_commit_tree(origin, &trees.base)?;

        let mut hash = Sha256::new();
        hash.update(b"aw-git-handoff-v1\0");
        super::hash_directory(
            &mut hash,
            origin.root(),
            &origin
                .identity
                .as_ref()
                .ok_or(Error::Storage("Git checkout identity unavailable"))?
                .root,
        )?;
        hash_part(&mut hash, target.as_os_str().as_encoded_bytes());
        hash_part(&mut hash, parent.as_bytes());
        hash_part(&mut hash, trees.base.as_bytes());
        hash_part(&mut hash, trees.staged.fingerprint().as_bytes());
        hash_part(&mut hash, trees.working.fingerprint().as_bytes());
        for path in &selected {
            hash_part(&mut hash, path.bytes());
        }
        let identity = format!("{:x}", hash.finalize());
        Ok(Self {
            origin: origin.clone(),
            target: target.to_owned(),
            parent,
            selected,
            trees,
            identity,
        })
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub fn base(&self) -> &str {
        &self.trees.base
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    pub fn selected_untracked(&self) -> &[RepoPath] {
        &self.selected
    }

    pub fn staged_fingerprint(&self) -> String {
        self.trees.staged.fingerprint()
    }

    pub fn working_fingerprint(&self) -> String {
        self.trees.working.fingerprint()
    }

    fn marker(&self) -> String {
        format!("aw-handoff-v1:{}", self.identity)
    }

    fn check_parent(&self) -> Result<()> {
        if parent_stamp(&self.target)? != self.parent {
            return Err(Error::Conflict("Git handoff destination parent changed"));
        }
        Ok(())
    }

    fn check_source(&self, write: bool) -> Result<()> {
        if HandoffTrees::read(&self.origin, &self.selected, write)? != self.trees {
            return Err(Error::Conflict("Git handoff source changed; review again"));
        }
        Ok(())
    }

    /// Materialize only the reviewed content. The new worktree has detached
    /// HEAD at the original base, the original stage-0 index and the selected
    /// working-tree contents. No original index or checkout edits.
    pub fn execute(&self) -> Result<Repository> {
        self.check_parent()?;
        check_fresh(&self.origin, &self.target)?;
        require_lock_absent(&self.origin, &self.marker())?;
        self.check_source(false)?;
        verify_commit_tree(&self.origin, self.base())?;
        // Persist the approved blobs, then compare the whole observation.
        self.check_source(true)?;
        self.check_parent()?;
        check_fresh(&self.origin, &self.target)?;
        if head(&self.origin)? != self.trees.base {
            return Err(Error::Conflict("Git handoff base changed"));
        }
        register_empty_worktree(&self.origin, &self.target, self.base(), &self.marker())?;
        let child = self.linked_checkout()?;
        let index = require_empty_checkout(&child)?;
        let trees = &self.trees;
        trees
            .staged
            .write_index(&child, &trees.base, &trees.base_tree, &index)?;
        if trees.working == trees.staged {
            checkout_index(&child, &index)?;
        } else {
            let private = PrivateIndexes::create(&child, &self.identity)?;
            let working_index = private.index(1);
            trees
                .working
                .write_index(&child, &trees.base, &trees.base_tree, &working_index)?;
            checkout_index(&child, &working_index)?;
            private.finish()?;
        }
        self.verify_checkout(&child)?;
        Ok(child)
    }

    fn linked_checkout(&self) -> Result<Repository> {
        self.check_parent()?;
        self.origin.validate_binding().map_err(git_error)?;
        check_linked_target(&self.target)?;
        let child = Repository::discover(self.origin.git(), &self.target).map_err(git_error)?;
        validate_linked_worktree(
            &self.origin,
            &child,
            &self.target,
            self.base(),
            &self.marker(),
        )?;
        Ok(child)
    }

    fn verify_checkout(&self, child: &Repository) -> Result<()> {
        PrivateIndexes::require_absent(child, &self.identity)?;
        verify_restored(child, &self.trees.staged, &self.trees.working)?;
        self.check_parent()?;
        validate_linked_worktree(
            &self.origin,
            child,
            &self.target,
            self.base(),
            &self.marker(),
        )
    }

    /// Observe only the original operation-marked worktree, using the
    /// retained reviewed trees rather than reading a now-changed source.
    /// An error means the exact materialization was not verified.
    pub fn inspect(&self) -> Result<Repository> {
        let child = self.linked_checkout()?;
        self.verify_checkout(&child)?;
        Ok(child)
    }
}
