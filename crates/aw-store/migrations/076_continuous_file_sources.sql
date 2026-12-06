CREATE TABLE durable_source_jobs_v76 (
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
    state TEXT NOT NULL CHECK(state IN ('waiting','completed','cancelled','failed')),
    version INTEGER NOT NULL CHECK(version IN (1,2)),
    start_checkpoint TEXT,
    CHECK ((state='waiting')=(version=1)),
    CHECK ((start_checkpoint IS NOT NULL)=(json_extract(condition_json,'$.kind')='changes')),
    CHECK ((next_check_ms IS NULL)=(source_binding IS NOT NULL))
);
INSERT INTO durable_source_jobs_v76
    SELECT job_ref,parent_turn_ref,origin_ref,owner_session,owner_branch,turn_id,
           created_by,create_request,condition_json,next_check_ms,source_binding,access_generation,
           writer_epoch,wake_generation,state,version,NULL
    FROM durable_source_jobs;
CREATE TEMP TABLE preserved_source_cancellations AS SELECT request_id,job_ref FROM durable_source_cancellations;
DROP TABLE durable_source_cancellations;
DROP TABLE durable_source_jobs;
ALTER TABLE durable_source_jobs_v76 RENAME TO durable_source_jobs;
CREATE INDEX IF NOT EXISTS durable_source_jobs_due ON durable_source_jobs(origin_ref,next_check_ms,job_ref)
  WHERE state='waiting' AND next_check_ms IS NOT NULL;
CREATE INDEX IF NOT EXISTS durable_source_jobs_file ON durable_source_jobs(origin_ref,created_by,job_ref)
  WHERE state='waiting' AND source_binding IS NOT NULL;
CREATE INDEX IF NOT EXISTS durable_source_jobs_origin ON durable_source_jobs(origin_ref) WHERE state='waiting';
CREATE TABLE IF NOT EXISTS durable_source_cancellations (
    request_id TEXT PRIMARY KEY,
    job_ref TEXT NOT NULL REFERENCES durable_source_jobs(job_ref)
);

INSERT INTO durable_source_cancellations SELECT request_id,job_ref FROM preserved_source_cancellations;
DROP TABLE preserved_source_cancellations;

-- Protected detail for the immutable marker. Generic commit-log readers and Agent Inputs see only its identity.
CREATE TABLE IF NOT EXISTS file_change_details (
    event_id TEXT PRIMARY KEY REFERENCES commit_log(event_id) ON DELETE CASCADE,
    data TEXT NOT NULL CHECK(json_valid(data) AND length(CAST(data AS BLOB))<=4096)
);
CREATE TRIGGER IF NOT EXISTS file_change_detail_immutable BEFORE UPDATE ON file_change_details BEGIN
    SELECT RAISE(ABORT,'file change detail immutable');
END;
CREATE TRIGGER IF NOT EXISTS file_change_detail_retained BEFORE DELETE ON file_change_details
WHEN EXISTS(SELECT 1 FROM commit_log WHERE event_id=OLD.event_id) BEGIN
    SELECT RAISE(ABORT,'file change marker still retained');
END;
