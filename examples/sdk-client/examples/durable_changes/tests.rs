use super::*;
use aw_client::contracts::{events::EventSubject, sources::FileChangeKind, DecimalU64};

#[test]
fn committed_invalidations_survive_restart_and_replay_after_interrupted_pages() -> Result<()> {
    let db_path = std::env::temp_dir().join(format!(
        "aw-durable-changes-{}.sqlite",
        aw_client::request_id()?
    ));
    let mut db = Connection::open(&db_path)?;
    let operation = OperationRef {
        origin_agent_ref: AgentRef::new("/d:acme/i:alice/p:core/a:main")?,
        operation_key: OperationKey::new("index:src")?,
    };
    let start = EventCheckpoint::try_from("ec1_original".to_owned())?;
    let next = EventCheckpoint::try_from("ec1_next".to_owned())?;
    let subject = EventSubject::parse(&format!(
        "d:acme.i:alice.p:core.a:main.t:1.j:src_{}.e:changed",
        "a".repeat(32)
    ))
    .expect("valid source Job subject");
    let stream = ChangeStream {
        subject: subject.clone(),
        after: start.clone(),
    };
    let watch = FileChanges::new("src", [FileChangeKind::Rename]);
    let saved =
        |db: &mut Connection| load_checkpoint(db, "local/alice", &operation, &watch, &stream);
    let dirty = |db: &Connection| -> rusqlite::Result<Vec<(String, String)>> {
        let mut q = db.prepare("SELECT path,at_checkpoint FROM aw_dirty ORDER BY path")?;
        let paths = q.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        paths.collect()
    };
    assert_eq!(saved(&mut db)?, start);
    assert!(load_checkpoint(&mut db, "local/bob", &operation, &watch, &stream).is_err());
    assert_eq!(dirty(&db)?, [(".".into(), start.as_str().into())]);
    // The downstream index completed its initial scan; a later gap must queue a new one.
    db.execute(
        "DELETE FROM aw_dirty WHERE path='.' AND at_checkpoint=?1",
        [start.as_str()],
    )?;
    let events: Vec<_> = [
        FileChange::Rename {
            from: "a".into(),
            to: "b".into(),
        },
        FileChange::RescanRequired {},
    ]
    .into_iter()
    .enumerate()
    .map(|(i, change)| EventFact {
        id: format!("file-{i}"),
        subject: subject.clone(),
        event_rev: DecimalU64::new(i as u64 + 1),
        data: Some(EventData::from(change)),
    })
    .collect();
    db.execute_batch(
        "CREATE TEMP TRIGGER interrupt BEFORE INSERT ON aw_dirty WHEN NEW.path='b'
                      BEGIN SELECT RAISE(ABORT, 'interrupted midway through the rename'); END;",
    )?;
    assert!(apply(&mut db, &start, &next, &events, false, &watch).is_err());
    drop(db);
    let mut db = Connection::open(&db_path)?;
    assert_eq!(saved(&mut db)?, start);
    assert!(dirty(&db)?.is_empty());
    apply(&mut db, &start, &next, &events, false, &watch)?;
    drop(db);
    let mut db = Connection::open(&db_path)?;
    assert_eq!(saved(&mut db)?, next);
    let rows = dirty(&db)?;
    assert_eq!(
        rows,
        [".", "a", "b"].map(|p| (p.to_owned(), next.as_str().to_owned()))
    );
    // A late duplicate must not reinstate a dirty path that was already reconciled.
    db.execute(
        "DELETE FROM aw_dirty WHERE path='a' AND at_checkpoint=?1",
        [next.as_str()],
    )?;
    apply(&mut db, &start, &next, &events, false, &watch)?;
    assert_eq!(dirty(&db)?.len(), 2);
    assert_eq!(saved(&mut db)?, next);
    drop(db);
    std::fs::remove_file(db_path)?;
    Ok(())
}
