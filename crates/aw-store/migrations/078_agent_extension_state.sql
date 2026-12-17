-- Private local extension State. History, Agent revisions and replication are separate.
CREATE TABLE agent_extension_state_log (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    extension_id TEXT NOT NULL CHECK(length(extension_id) BETWEEN 1 AND 48),
    state_key TEXT NOT NULL CHECK(length(state_key) BETWEEN 1 AND 48),
    seq INTEGER NOT NULL CHECK(typeof(seq)='integer' AND seq>0),
    schema_version INTEGER NOT NULL CHECK(schema_version BETWEEN 1 AND 4294967295),
    semantic_contract TEXT NOT NULL CHECK(length(semantic_contract) BETWEEN 1 AND 256),
    value BLOB NOT NULL CHECK(typeof(value)='blob' AND length(value) BETWEEN 1 AND 65536),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,branch_id,extension_id,state_key,seq),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT
) WITHOUT ROWID;
CREATE TRIGGER agent_extension_state_immutable_update BEFORE UPDATE ON agent_extension_state_log
BEGIN SELECT RAISE(ABORT,'Agent extension State is immutable'); END;
CREATE TRIGGER agent_extension_state_immutable_delete BEFORE DELETE ON agent_extension_state_log
BEGIN SELECT RAISE(ABORT,'Agent extension State is immutable'); END;
