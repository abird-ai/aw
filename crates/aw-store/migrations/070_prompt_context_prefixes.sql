-- Exact per-occurrence UTF-8 prefix bounds under the original immutable fact.
-- NULL retains full-artifact semantics and bytes; legacy rows are not backfilled.
ALTER TABLE context_prompt_projections ADD COLUMN prefix_bytes_json TEXT CHECK (
    prefix_bytes_json IS NULL OR (
        json_valid(prefix_bytes_json)
        AND json_type(prefix_bytes_json)='array'
        AND json_array_length(prefix_bytes_json)=json_array_length(artifact_ids_json)
    )
);
