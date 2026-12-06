-- Schedules opt into one Agent audience at definition. Keep the original grant.
CREATE TABLE IF NOT EXISTS pipeline_schedule_event_routes (
    schedule_id TEXT PRIMARY KEY REFERENCES pipeline_schedules(id) ON DELETE CASCADE,
    agent_ref TEXT NOT NULL,
    access_generation BLOB NOT NULL CHECK(length(access_generation)=32),
    restore_generation INTEGER NOT NULL,
    writer_epoch INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS pipeline_schedule_event_facts (
    occurrence_id TEXT PRIMARY KEY REFERENCES pipeline_schedule_occurrences(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK(status IN ('published','withheld'))
);
