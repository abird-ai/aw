-- Original routing owner retains source provenance; no historical backfill.
CREATE TABLE routing_harness_constraints(
    operation_id TEXT PRIMARY KEY REFERENCES routing_operations(id) ON DELETE RESTRICT,
    revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    binding_revision INTEGER NOT NULL,
    CHECK((revision IS NULL AND binding_revision=0)
       OR (revision IS NOT NULL AND binding_revision>0))
);
CREATE TRIGGER routing_harness_constraints_immutable_update
BEFORE UPDATE ON routing_harness_constraints BEGIN
    SELECT RAISE(ABORT,'routing harness constraint is immutable');
END;
CREATE TRIGGER routing_harness_constraints_immutable_delete
BEFORE DELETE ON routing_harness_constraints BEGIN
    SELECT RAISE(ABORT,'routing harness constraint is immutable');
END;
