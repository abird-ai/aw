use super::*;
use std::fs;

fn fixture() -> (PathBuf, PathBuf, Root) {
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).unwrap();
    let base = std::env::temp_dir().join(format!(
        "aw-inotify-{}-{}",
        std::process::id(),
        u64::from_ne_bytes(nonce)
    ));
    let tree = base.join("tree");
    fs::create_dir_all(tree.join("sub")).unwrap();
    let root = Root::open(&base).unwrap();
    (base, tree, root)
}

#[test]
fn directory_stream_tracks_scoped_changes_and_new_subtrees() {
    let (base, tree, root) = fixture();
    fs::write(tree.join("sub/before"), b"a").unwrap();
    let mut stream = root.watch_directory("tree", true, None).unwrap();
    fs::rename(tree.join("sub/before"), tree.join("sub/after")).unwrap();
    let batch = stream.read_changes(&root).unwrap();
    assert!(batch.changes.contains(&DirectoryChange::Rename {
        from: "sub/before".into(),
        to: "sub/after".into(),
    }));
    assert!(!batch.rescan);

    fs::write(tree.join("sub/after"), b"b").unwrap();
    assert!(stream
        .read_changes(&root)
        .unwrap()
        .changes
        .contains(&DirectoryChange::Modify("sub/after".into())));
    fs::remove_file(tree.join("sub/after")).unwrap();
    assert!(stream
        .read_changes(&root)
        .unwrap()
        .changes
        .contains(&DirectoryChange::Remove("sub/after".into())));

    // Only the new subtree is armed, and its initial coverage gap is explicit.
    fs::create_dir(tree.join("new-directory")).unwrap();
    fs::write(tree.join("new-directory/before-arm"), b"a").unwrap();
    let batch = stream.read_changes(&root).unwrap();
    assert!(batch.rescan && !batch.rearm);
    assert!(batch
        .changes
        .contains(&DirectoryChange::Create("new-directory".into())));
    fs::write(tree.join("new-directory/after-arm"), b"b").unwrap();
    assert!(stream
        .read_changes(&root)
        .unwrap()
        .changes
        .contains(&DirectoryChange::Create("new-directory/after-arm".into())));

    // Delayed inotify events for retired private stage names must reveal only the publication.
    root.create("tree/published", "done", &|| false).unwrap();
    let batch = stream.read_changes(&root).unwrap();
    assert!(batch
        .changes
        .contains(&DirectoryChange::Create("published".into())));
    assert!(batch.changes.iter().all(|c| matches!(c,
    DirectoryChange::Create(path) | DirectoryChange::Modify(path) if path == "published")));

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn moving_an_ancestor_or_subtree_never_discloses_queued_external_names() {
    let (base, tree, root) = fixture();
    let mut stream = root.watch_directory("tree", true, None).unwrap();
    fs::rename(tree.join("sub"), base.join("outside")).unwrap();
    fs::write(base.join("outside/secret"), b"private").unwrap();
    let batch = stream.read_changes(&root).unwrap();
    assert!(batch.rescan && batch.rearm);
    assert!(!format!("{:?}", batch.changes).contains("secret"));

    // Changes to an ancestor moving the watched root also invalidate the queue.
    fs::create_dir(tree.join("nested")).unwrap();
    let mut nested = root.watch_directory("tree/nested", false, None).unwrap();
    fs::rename(&tree, base.join("moved")).unwrap();
    fs::write(base.join("moved/nested/secret"), b"private").unwrap();
    let batch = nested.read_changes(&root).unwrap();
    assert!(batch.rescan && batch.rearm && batch.changes.is_empty());

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn excluded_state_cannot_feed_its_own_watch_after_a_rename() {
    let (base, _, root) = fixture();
    // Host writes must never observe themselves. Keep the live state directory
    // excluded after a rename, while ordinary siblings remain observable.
    let state = base.join("state");
    fs::create_dir_all(state.join("journal")).unwrap();
    let state_fd = File::open(&state).unwrap();
    let mut all = root
        .watch_directory(".", true, Some(state_fd.try_clone().unwrap()))
        .unwrap();
    assert!(root
        .watch_directory("state/journal", false, Some(state_fd.try_clone().unwrap()))
        .is_err());
    fs::write(state.join("wal"), b"commit").unwrap();
    fs::write(state.join("journal/private"), b"commit").unwrap();
    fs::write(base.join("public-sibling"), b"ok").unwrap();
    let batch = all.read_changes(&root).unwrap();
    assert!(batch
        .changes
        .contains(&DirectoryChange::Create("public-sibling".into())));
    assert!(
        !batch.rescan
            && batch.changes.iter().all(|c| matches!(c,
    DirectoryChange::Create(path) | DirectoryChange::Modify(path) if path == "public-sibling"))
    );
    fs::rename(&state, base.join("renamed-state")).unwrap();
    let mut all = root.watch_directory(".", true, Some(state_fd)).unwrap();
    fs::write(base.join("renamed-state/wal"), b"next").unwrap();
    assert!(
        matches!(all.read_changes(&root), Err(ScopedError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock)
    );

    fs::remove_dir_all(base).unwrap();
}

#[test]
fn kernel_overflow_and_unrepresentable_names_mark_gaps() {
    let (base, tree, root) = fixture();
    let mut stream = root.watch_directory("tree", true, None).unwrap();
    // The Linux overflow sentinel discards the entire ambiguous batch.
    let batch = stream
        .apply_records(
            &root,
            vec![Raw {
                wd: -1,
                mask: libc::IN_Q_OVERFLOW,
                cookie: 0,
                named: false,
                name: None,
            }],
        )
        .unwrap();
    assert!(batch.rescan && batch.rearm && batch.changes.is_empty());

    // The granted root is watchable. A shallow subscription never reports child paths.
    let mut shallow = root.watch_directory(".", false, None).unwrap();
    fs::write(tree.join("nested-child"), b"content").unwrap();
    fs::write(base.join("direct"), b"content").unwrap();
    let batch = shallow.read_changes(&root).unwrap();
    assert!(batch
        .changes
        .contains(&DirectoryChange::Create("direct".into())));
    assert!(!format!("{:?}", batch.changes).contains("nested-child"));

    // Non-UTF-8 notifications never pass a lossy filename to the event consumer.
    use std::os::unix::ffi::OsStrExt;
    let invalid = std::ffi::OsStr::from_bytes(b"invalid-\xff");
    fs::write(base.join(invalid), b"content").unwrap();
    let batch = shallow.read_changes(&root).unwrap();
    assert!(batch.rescan && batch.changes.is_empty());

    fs::remove_dir_all(base).unwrap();
}
