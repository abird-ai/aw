-- Initial native adoption and exact provenance on the original Turn owner.
ALTER TABLE agent_state_current
    ADD COLUMN desired_harness_revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT;
ALTER TABLE agent_state_current
    ADD COLUMN harness_binding_rev INTEGER NOT NULL DEFAULT 0
    CHECK((desired_harness_revision IS NULL AND harness_binding_rev=0)
       OR (desired_harness_revision IS NOT NULL AND harness_binding_rev>0));

CREATE TABLE run_harness(
    run_id TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE RESTRICT,
    revision TEXT NOT NULL REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    binding_revision INTEGER NOT NULL CHECK(binding_revision>0)
);
CREATE TRIGGER run_harness_immutable_update BEFORE UPDATE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;
CREATE TRIGGER run_harness_immutable_delete BEFORE DELETE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;
