-- Progress is carried by each reader. Durable recipients and handler receipts
-- keep their independent cursor tables.
DROP TABLE IF EXISTS event_read_cursors_current;
CREATE TABLE IF NOT EXISTS event_read_checkpoint_key (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    secret BLOB NOT NULL CHECK (typeof(secret) = 'blob' AND length(secret) = 32)
);
