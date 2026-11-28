-- Preserve exact historical rows; absence remains unknown legacy provenance.
CREATE TABLE run_harness_next(
    run_id TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE RESTRICT,
    revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    binding_revision INTEGER NOT NULL,
    CHECK((revision IS NULL AND binding_revision=0)
       OR (revision IS NOT NULL AND binding_revision>0))
);
INSERT INTO run_harness_next SELECT run_id,revision,binding_revision FROM run_harness;
DROP TABLE run_harness;
ALTER TABLE run_harness_next RENAME TO run_harness;
CREATE TRIGGER run_harness_immutable_update BEFORE UPDATE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;
CREATE TRIGGER run_harness_immutable_delete BEFORE DELETE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;

-- A new untargeted run captures once when its first Agent target becomes known.
-- Historical runs never acquire reconstructed constraints.
ALTER TABLE pipeline_runs ADD COLUMN harness_constraint_version INTEGER NOT NULL DEFAULT 0
    CHECK(harness_constraint_version IN (0,1));
CREATE TABLE pipeline_harness_constraints(
    pipeline_run_id TEXT PRIMARY KEY REFERENCES pipeline_runs(id) ON DELETE RESTRICT,
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    binding_revision INTEGER NOT NULL,
    FOREIGN KEY(session_id,branch_id) REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT,
    CHECK((revision IS NULL AND binding_revision=0)
       OR (revision IS NOT NULL AND binding_revision>0))
);
CREATE TRIGGER pipeline_harness_constraints_immutable_update BEFORE UPDATE ON pipeline_harness_constraints BEGIN
    SELECT RAISE(ABORT,'pipeline harness constraint is immutable');
END;
CREATE TRIGGER pipeline_harness_constraints_immutable_delete BEFORE DELETE ON pipeline_harness_constraints BEGIN
    SELECT RAISE(ABORT,'pipeline harness constraint is immutable');
END;

-- Original step intent and its one admitted native Turn; receipt_json stays a projection.
ALTER TABLE pipeline_step_attempts ADD COLUMN agent_session_id TEXT REFERENCES sessions(id) ON DELETE RESTRICT;
ALTER TABLE pipeline_step_attempts ADD COLUMN agent_branch_id TEXT REFERENCES branches(id) ON DELETE RESTRICT
    CHECK((agent_session_id IS NULL)=(agent_branch_id IS NULL));
ALTER TABLE pipeline_step_attempts ADD COLUMN agent_prompt_sha256 TEXT
    CHECK((agent_session_id IS NULL AND agent_prompt_sha256 IS NULL)
       OR (agent_session_id IS NOT NULL AND agent_prompt_sha256 IS NOT NULL AND length(agent_prompt_sha256)=64
           AND agent_prompt_sha256 NOT GLOB '*[^0-9a-f]*'));
ALTER TABLE pipeline_step_attempts ADD COLUMN native_run_id TEXT REFERENCES runs(id) ON DELETE RESTRICT
    CHECK(native_run_id IS NULL OR agent_session_id IS NOT NULL);
CREATE UNIQUE INDEX pipeline_step_native_run ON pipeline_step_attempts(native_run_id)
    WHERE native_run_id IS NOT NULL;
CREATE TRIGGER pipeline_step_agent_target_immutable
BEFORE UPDATE OF agent_session_id,agent_branch_id,agent_prompt_sha256 ON pipeline_step_attempts
WHEN OLD.agent_session_id IS NOT NULL AND
    (NEW.agent_session_id IS NOT OLD.agent_session_id OR NEW.agent_branch_id IS NOT OLD.agent_branch_id
     OR NEW.agent_prompt_sha256 IS NOT OLD.agent_prompt_sha256)
BEGIN SELECT RAISE(ABORT,'pipeline Agent target is immutable'); END;
CREATE TRIGGER pipeline_step_native_run_immutable
BEFORE UPDATE OF native_run_id ON pipeline_step_attempts
WHEN OLD.native_run_id IS NOT NULL AND NEW.native_run_id IS NOT OLD.native_run_id
BEGIN SELECT RAISE(ABORT,'pipeline native run is immutable'); END;
