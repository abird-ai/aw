//! Local blocking stores share one async ingress. No task or pool at construction.
use crate::api::{OpenedBranch, SessionBackend, SessionBinding, SessionCursor};
use crate::api::{PageSize, SessionListing, SessionPage, SessionPosition};
use aw_agent_core::{Error, PrincipalId, Result};
use std::{path::Path, sync::Arc};

#[derive(Clone)]
pub struct Local<B>(B);

/// An authenticated principal supplied by the trusted embedding host.
/// Borrowing a handle never substitutes for the backend's current ACL check.
pub struct Sessions<'a, B> {
    backend: &'a B,
    actor: &'a PrincipalId,
}

use crate::api::blocking;

#[cfg(feature = "sqlite")]
impl Local<aw_store_sqlite::SessionStore> {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_owned();
        blocking(move || aw_store_sqlite::SessionStore::open(&path).map(Self)).await
    }
}

#[cfg(feature = "jsonl")]
impl Local<aw_store_jsonl::JsonlStore> {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_owned();
        blocking(move || {
            aw_store_jsonl::JsonlStore::open(path).map(|backend| Self(backend.offload_journal()))
        })
        .await
    }
}

impl<B> Local<B> {
    pub fn backend(&self) -> &B {
        &self.0
    }

    pub fn sessions<'a>(&'a self, actor: &'a PrincipalId) -> Sessions<'a, B> {
        Sessions {
            backend: &self.0,
            actor,
        }
    }
}

fn capture(cursor: Arc<dyn SessionCursor>, session: &str, branch: &str) -> Result<OpenedBranch> {
    let view = cursor.view()?;
    let bound = cursor.branch()?;
    if cursor.session_id() != session
        || bound.id != branch
        || bound.session_id != session
        || view.branch.id != branch
        || view.branch.session_id != session
        || view.branch.revision != bound.revision
        || view.branch.head != bound.head
    {
        return Err(Error::Conflict("branch changed while opening"));
    }
    OpenedBranch::new(view, cursor.journal())
}

impl<B: SessionBackend + Clone + 'static> Sessions<'_, B> {
    pub async fn create(&self, title: &str, binding: SessionBinding) -> Result<OpenedBranch> {
        let backend = self.backend.clone();
        let actor = self.actor.clone();
        let title = title.to_owned();
        blocking(move || {
            let (session, branch, cursor) = backend.create(&actor, &title, binding)?;
            capture(cursor, &session.id, &branch.id)
        })
        .await
    }

    pub async fn open(&self, session: &str, branch: &str) -> Result<OpenedBranch> {
        let backend = self.backend.clone();
        let actor = self.actor.clone();
        let session = session.to_owned();
        let branch = branch.to_owned();
        blocking(move || capture(backend.open(&actor, &session, &branch)?, &session, &branch)).await
    }
}

impl<B: SessionListing + Clone + 'static> Sessions<'_, B> {
    pub async fn list(&self, after: Option<&SessionPosition>, limit: usize) -> Result<SessionPage> {
        let size = PageSize::new(limit)?;
        let after = after.cloned();
        let actor = self.actor.clone();
        let backend = self.backend.clone();
        blocking(move || backend.page(&actor, after.as_ref(), size)).await
    }
}

impl<B: crate::api::SessionFork + Clone + 'static> Sessions<'_, B> {
    pub async fn fork(&self, request: &crate::Fork) -> Result<OpenedBranch> {
        let backend = self.backend.clone();
        let actor = self.actor.clone();
        let request = request.clone();
        blocking(move || backend.fork_at(&actor, &request)).await
    }
}

impl<B> crate::SessionAccess for Sessions<'_, B>
where
    B: SessionBackend + SessionListing + crate::api::SessionFork + Clone + 'static,
{
    async fn create(&self, title: &str, binding: SessionBinding) -> Result<OpenedBranch> {
        self.create(title, binding).await
    }
    async fn open(&self, session: &str, branch: &str) -> Result<OpenedBranch> {
        self.open(session, branch).await
    }
    async fn list(&self, after: Option<&SessionPosition>, limit: usize) -> Result<SessionPage> {
        self.list(after, limit).await
    }
    async fn fork(&self, request: &crate::Fork) -> Result<OpenedBranch> {
        self.fork(request).await
    }
}
