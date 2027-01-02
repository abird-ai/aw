#![cfg(all(unix, any(feature = "sqlite", feature = "jsonl")))]
mod support;
use aw_agent_core::PrincipalId;
use aw_store::{
    api::{SessionBackend, SessionFork, SessionListing},
    Fork, Local,
};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::Path,
};

async fn exercise<B: SessionBackend + SessionListing + SessionFork + Clone + 'static>(
    db: Local<B>,
    root: &Path,
) {
    let owner = PrincipalId::new("local").unwrap();
    let sessions = db.sessions(&owner);
    let binding = support::binding(root);
    let branch = sessions.create("one", binding.clone()).await.unwrap();
    let id = branch.view().session.id.clone();
    let main = branch.view().branch.id.clone();
    let stale = Fork::new(branch.view(), "stale", 1).unwrap();
    support::drive(branch).await;
    assert!(sessions.fork(&stale).await.is_err());
    let reopened = sessions.open(&id, &main).await.unwrap();
    let recorded = &reopened.view().history.turns[0];
    assert_eq!(recorded.answer, "kept");
    assert_eq!(recorded.invocations.len(), 1);
    assert!(db
        .sessions(&PrincipalId::new("outsider").unwrap())
        .open(&id, &main)
        .await
        .is_err());
    sessions.create("two", binding).await.unwrap();
    let first = sessions.list(None, 1).await.unwrap();
    let second = sessions
        .list(Some(first.next.as_ref().unwrap()), 1)
        .await
        .unwrap();
    assert_eq!(first.items.len(), 1);
    assert_eq!(second.items.len(), 1);
    assert_ne!(first.items[0].id, second.items[0].id);
    assert!(second.next.is_none());
    assert!(sessions.list(None, 129).await.is_err());

    let request = Fork::new(reopened.view(), "other approach", 2).unwrap();
    let dest = request.destination(db.backend().descriptor().kind).unwrap();
    assert!(db
        .sessions(&PrincipalId::new("outsider").unwrap())
        .fork(&request)
        .await
        .is_err());
    let fork = sessions.fork(&request).await.unwrap();
    assert_eq!(fork.view().session.id, dest.session_id);
    assert_eq!(fork.view().branch.id, dest.branch_id);
    assert_eq!(
        fork.view().history.turns[0].invocations,
        recorded.invocations
    );
    assert!(fork.view().branch.active_run.is_none());
    assert!(sessions.fork(&request).await.is_err());
    support::drive(fork).await;
    assert_eq!(
        sessions
            .open(&dest.session_id, &dest.branch_id)
            .await
            .unwrap()
            .view()
            .history
            .turns
            .len(),
        2
    );
    assert_eq!(
        sessions
            .open(&id, &main)
            .await
            .unwrap()
            .view()
            .history
            .turns
            .len(),
        1
    );
}

#[tokio::test]
async fn local_owners_share_one_execution_and_paging_contract() {
    let tmp = std::env::temp_dir().canonicalize().unwrap();
    let root = tmp.join(format!("aw-facade-{:016x}", getrandom::u64().unwrap()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let meta = fs::symlink_metadata(&root).unwrap();
    #[cfg(feature = "sqlite")]
    exercise(
        aw_store::Sqlite::open(root.join("sqlite")).await.unwrap(),
        &root,
    )
    .await;
    #[cfg(feature = "jsonl")]
    exercise(
        aw_store::Jsonl::open(root.join("jsonl")).await.unwrap(),
        &root,
    )
    .await;
    let current = fs::symlink_metadata(&root).unwrap();
    assert_eq!(root.canonicalize().unwrap(), root);
    assert_eq!(
        (meta.dev(), meta.ino(), meta.uid()),
        (current.dev(), current.ino(), current.uid())
    );
    fs::remove_dir_all(&root).unwrap();
}
