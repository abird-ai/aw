-- Index the original auxiliary start and terminal facts; no second operation owner.
CREATE INDEX commit_log_auxiliary_target
    ON commit_log(entity_id,json_extract(payload_json,'$.branch_id'),seq)
    WHERE entity_type='session' AND kind='auxiliary.started';
CREATE INDEX commit_log_auxiliary_operation
    ON commit_log(json_extract(payload_json,'$.operation_id'),kind,seq)
    WHERE entity_type='session' AND kind IN ('auxiliary.started','auxiliary.finished');
