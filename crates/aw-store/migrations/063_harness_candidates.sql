-- Private immutable metadata candidates. Native handles and Agent bindings remain separate.
CREATE TABLE harness_candidates (
    revision TEXT PRIMARY KEY CHECK(length(revision) BETWEEN 1 AND 128),
    owner_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    project_ref TEXT NOT NULL,
    digest TEXT NOT NULL CHECK(length(digest)=64),
    payload_ref_1 TEXT NOT NULL CHECK(length(payload_ref_1)=68),
    payload_ref_2 TEXT CHECK(payload_ref_2 IS NULL OR length(payload_ref_2)=68),
    payload_bytes INTEGER NOT NULL CHECK(payload_bytes BETWEEN 1 AND 131072),
    created_at INTEGER NOT NULL,
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT,
    UNIQUE(owner_user_id,session_id,branch_id,digest),
    CHECK((payload_bytes>65536)=(payload_ref_2 IS NOT NULL))
);
CREATE TRIGGER harness_candidates_immutable_update BEFORE UPDATE ON harness_candidates BEGIN
    SELECT RAISE(ABORT,'harness candidates are immutable');
END;
CREATE TRIGGER harness_candidates_immutable_delete BEFORE DELETE ON harness_candidates BEGIN
    SELECT RAISE(ABORT,'harness candidates are immutable');
END;
