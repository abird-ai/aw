-- Exact original prompt projection; legacy membership has no reconstructed order.
CREATE TABLE context_prompt_projections (
    prompt_node TEXT PRIMARY KEY NOT NULL REFERENCES nodes(id),
    artifact_ids_json TEXT NOT NULL CHECK (
        json_valid(artifact_ids_json)
        AND json_type(artifact_ids_json)='array'
        AND json_array_length(artifact_ids_json)<=8
    )
);
CREATE TRIGGER prompt_projection_immutable_update BEFORE UPDATE ON context_prompt_projections
BEGIN SELECT RAISE(ABORT,'prompt context projection immutable'); END;
CREATE TRIGGER prompt_projection_immutable_delete BEFORE DELETE ON context_prompt_projections
BEGIN SELECT RAISE(ABORT,'prompt context projection immutable'); END;
