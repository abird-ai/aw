CREATE TABLE IF NOT EXISTS durable_source_jobs (
    job_ref TEXT PRIMARY KEY,
    parent_turn_ref TEXT NOT NULL,
    origin_ref TEXT NOT NULL,
    owner_session TEXT NOT NULL REFERENCES sessions(id),
    owner_branch TEXT NOT NULL REFERENCES branches(id),
    turn_id INTEGER NOT NULL CHECK(turn_id>0),
    created_by TEXT NOT NULL,
    create_request TEXT NOT NULL UNIQUE,
    condition_json TEXT NOT NULL CHECK(json_valid(condition_json)),
    -- The immutable deadline lives in condition_json. A blocked authority may back off its next check.
    next_check_ms INTEGER CHECK(next_check_ms>=0),
    source_binding BLOB CHECK(source_binding IS NULL OR length(source_binding)=32),
    access_generation BLOB NOT NULL CHECK(length(access_generation)=32),
    writer_epoch INTEGER NOT NULL,
    wake_generation INTEGER CHECK(wake_generation>0),
    state TEXT NOT NULL CHECK(state IN ('waiting','completed','cancelled')),
    version INTEGER NOT NULL CHECK(version IN (1,2)),
    CHECK ((state='waiting')=(version=1)),
    CHECK ((next_check_ms IS NULL)=(source_binding IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS durable_source_jobs_due ON durable_source_jobs(origin_ref,next_check_ms,job_ref)
  WHERE state='waiting' AND next_check_ms IS NOT NULL;
CREATE INDEX IF NOT EXISTS durable_source_jobs_file ON durable_source_jobs(origin_ref,created_by,job_ref)
  WHERE state='waiting' AND source_binding IS NOT NULL;
CREATE INDEX IF NOT EXISTS durable_source_jobs_origin ON durable_source_jobs(origin_ref) WHERE state='waiting';
CREATE TABLE IF NOT EXISTS durable_source_cancellations (
    request_id TEXT PRIMARY KEY,
    job_ref TEXT NOT NULL REFERENCES durable_source_jobs(job_ref)
);
