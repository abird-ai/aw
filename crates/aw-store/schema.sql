-- AW SQLite Store. One fresh schema; the owner supplies the version and per-Store seeds.

-- Sessions, branches and Turn journals

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 160),
    binding_json TEXT NOT NULL CHECK(json_valid(binding_json)),
    project_key TEXT NOT NULL,
    root_key TEXT NOT NULL,
    root_node TEXT NOT NULL,
    next_turn INTEGER NOT NULL DEFAULT 1 CHECK(next_turn > 0),
    import_review_needed INTEGER NOT NULL DEFAULT 0 CHECK(import_review_needed IN (0,1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id),
    workspace_id TEXT REFERENCES workspaces(workspace_id),
    FOREIGN KEY(id, root_node) REFERENCES nodes(session_id, id) DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX sessions_by_project ON sessions(project_key,id);

CREATE INDEX sessions_agent_namespace
    ON sessions(workspace_id,owner_user_id,id);

CREATE TRIGGER session_participation_state_on_session_insert
AFTER INSERT ON sessions
BEGIN
    INSERT INTO session_participation_state(
        session_id,audience_epoch,management_revision,updated_at
    ) VALUES(NEW.id,1,1,NEW.updated_at);
END;

CREATE TABLE members (
    session_id TEXT NOT NULL REFERENCES sessions(id),
    principal TEXT NOT NULL,
    can_append INTEGER NOT NULL CHECK(can_append IN (0,1)),
    principal_user_id TEXT REFERENCES users(user_id),
    PRIMARY KEY(session_id,principal)
);

CREATE TABLE branches (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 80),
    head TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
    active_run TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE(session_id,name),
    FOREIGN KEY(session_id,head) REFERENCES nodes(session_id,id)
);

CREATE INDEX branches_agent_namespace
    ON branches(session_id,created_at,id);

CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    branch_id TEXT NOT NULL REFERENCES branches(id),
    turn_id INTEGER NOT NULL CHECK(turn_id>0),
    prompt_node TEXT NOT NULL REFERENCES nodes(id),
    identity_json TEXT NOT NULL CHECK(json_valid(identity_json)),
    root_key TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled','incomplete','interrupted')),
    possible_effect INTEGER NOT NULL DEFAULT 0 CHECK(possible_effect IN (0,1)),
    final_node TEXT REFERENCES nodes(id),
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    operation_id TEXT NOT NULL REFERENCES llm_operations(id),
    attempt_no INTEGER NOT NULL DEFAULT 1 CHECK(attempt_no>0),
    produced_from_head TEXT NOT NULL,
    produced_from_revision INTEGER NOT NULL CHECK(produced_from_revision>=0),
    attach_status TEXT NOT NULL DEFAULT 'pending' CHECK(attach_status IN ('pending','attached','conflict')),
    produced_from_writer_epoch INTEGER NOT NULL DEFAULT 1 CHECK(produced_from_writer_epoch>0),
    owner_process_id TEXT
    REFERENCES local_process_incarnations(process_id),
    owner_store_generation INTEGER
    CHECK(owner_store_generation IS NULL OR owner_store_generation>0),
    event_input_delivery_id TEXT
    REFERENCES agent_event_inputs(delivery_id) ON DELETE RESTRICT,
    event_causal_root TEXT
    CHECK(event_causal_root IS NULL OR length(event_causal_root) BETWEEN 1 AND 256),
    event_causal_parent_hop INTEGER
    CHECK(event_causal_parent_hop IS NULL OR event_causal_parent_hop BETWEEN 0 AND 16),
    opening_retry_projection BLOB CHECK(opening_retry_projection IS NULL OR length(opening_retry_projection)=32),
    startup_retry INTEGER NOT NULL DEFAULT 0 CHECK(startup_retry=0 OR (startup_retry=1 AND opening_retry_projection IS NOT NULL)),
    UNIQUE(session_id,turn_id),
    UNIQUE(operation_id,attempt_no)
);

CREATE UNIQUE INDEX one_active_run_per_root ON runs(root_key) WHERE status='running';

CREATE INDEX runs_by_local_process
    ON runs(owner_process_id,owner_store_generation,status,attach_status);

CREATE UNIQUE INDEX runs_event_input_delivery
    ON runs(event_input_delivery_id)
    WHERE event_input_delivery_id IS NOT NULL;

-- Private host evidence only. Index 0 is the original prompt; later indices
-- address incorporated User messages in the immutable final Turn trace.
CREATE TABLE run_input_attribution (
    run_id TEXT NOT NULL REFERENCES runs(id),
    message_index INTEGER NOT NULL CHECK(message_index BETWEEN 0 AND 1023),
    origin TEXT NOT NULL CHECK(origin IN ('unknown','human','automation','agent')),
    tags_json TEXT NOT NULL CHECK(length(tags_json)<=1585 AND json_valid(tags_json)
        AND json_type(tags_json)='array' AND json_array_length(tags_json)<=16),
    actor TEXT CHECK(actor IS NULL OR (message_index>0 AND length(actor) BETWEEN 1 AND 128)),
    PRIMARY KEY(run_id,message_index)
) WITHOUT ROWID;
CREATE TRIGGER run_input_attribution_immutable_update BEFORE UPDATE ON run_input_attribution
BEGIN SELECT RAISE(ABORT,'input attribution is immutable'); END;
CREATE TRIGGER run_input_attribution_immutable_delete BEFORE DELETE ON run_input_attribution
BEGIN SELECT RAISE(ABORT,'input attribution is immutable'); END;

CREATE TABLE run_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL REFERENCES runs(id),
    kind TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    created_at INTEGER NOT NULL
);

CREATE INDEX events_by_run ON run_events(run_id,seq);
CREATE INDEX chat_starts_by_time ON run_events(created_at) WHERE kind='invocation_started';

CREATE TRIGGER events_immutable_update BEFORE UPDATE ON run_events BEGIN SELECT RAISE(ABORT,'events are immutable'); END;

CREATE TRIGGER events_immutable_delete BEFORE DELETE ON run_events BEGIN SELECT RAISE(ABORT,'events are immutable'); END;

CREATE TABLE invocation_receipts (
    run_id TEXT NOT NULL REFERENCES runs(id),
    ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 1 AND 32),
    identity_json TEXT NOT NULL CHECK(json_valid(identity_json)),
    metadata_json TEXT CHECK(metadata_json IS NULL OR json_valid(metadata_json)),
    state TEXT NOT NULL CHECK(state IN ('started','received','unknown')),
    -- One reservation per original invocation, shared by all matching ceilings.
    reserved_tokens INTEGER CHECK(reserved_tokens>=0),
    reserved_usd_micros INTEGER CHECK(reserved_usd_micros>=0),
    settled_tokens INTEGER CHECK(settled_tokens>=0),
    settled_usd_micros INTEGER CHECK(settled_usd_micros>=0),
    retry_projection BLOB CHECK(retry_projection IS NULL OR length(retry_projection)=32),
    PRIMARY KEY(run_id,ordinal)
);

CREATE TRIGGER immutable_restart_requirement BEFORE UPDATE OF opening_retry_projection,startup_retry ON runs
BEGIN SELECT RAISE(ABORT,'restart requirement is immutable'); END;
CREATE TRIGGER immutable_retry_projection BEFORE UPDATE OF retry_projection ON invocation_receipts
BEGIN SELECT RAISE(ABORT,'retry projection is immutable'); END;
CREATE TRIGGER retain_retry_projection BEFORE DELETE ON invocation_receipts WHEN OLD.retry_projection IS NOT NULL
BEGIN SELECT RAISE(ABORT,'retry projection is immutable'); END;

-- A disproven executor bound stays unsafe across renewal and owner restart.
CREATE INDEX chat_token_overruns ON invocation_receipts(settled_tokens) WHERE settled_tokens>reserved_tokens;
CREATE INDEX chat_usd_overruns ON invocation_receipts(settled_usd_micros) WHERE settled_usd_micros>reserved_usd_micros;

CREATE TABLE hazards (
    run_id TEXT PRIMARY KEY REFERENCES runs(id),
    session_id TEXT NOT NULL REFERENCES sessions(id),
    root_key TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('running','needs_inspection','settled')),
    note TEXT,
    updated_at INTEGER NOT NULL
);

CREATE INDEX hazards_by_root ON hazards(root_key,state);

CREATE TABLE web_requests (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    actor TEXT NOT NULL,
    request_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    branch_id TEXT NOT NULL REFERENCES branches(id),
    view_revision INTEGER NOT NULL,
    native_run_id TEXT REFERENCES runs(id),
    state TEXT NOT NULL CHECK(state IN ('accepted','settled','interrupted')),
    created_at INTEGER NOT NULL,
    owner_process_id TEXT
    REFERENCES local_process_incarnations(process_id),
    owner_store_generation INTEGER
    CHECK(owner_store_generation IS NULL OR owner_store_generation>0),
    UNIQUE(actor,request_id)
);

CREATE INDEX web_requests_by_local_process
    ON web_requests(owner_process_id,owner_store_generation,state);

CREATE TABLE nodes (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    parent_id TEXT,
    kind TEXT NOT NULL CHECK(kind IN ('root','prompt','turn','checkpoint','context_import','context_compaction')),
    actor TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    created_at INTEGER NOT NULL,
    UNIQUE(session_id,id),
    CHECK((kind='root' AND parent_id IS NULL) OR (kind<>'root' AND parent_id IS NOT NULL)),
    FOREIGN KEY(session_id,parent_id) REFERENCES nodes(session_id,id)
);

CREATE UNIQUE INDEX one_root_per_session ON nodes(session_id) WHERE kind='root';

CREATE INDEX nodes_by_session ON nodes(session_id,seq);

CREATE TRIGGER node_parent_first BEFORE INSERT ON nodes WHEN NEW.parent_id IS NOT NULL BEGIN
    SELECT CASE WHEN NOT EXISTS(SELECT 1 FROM nodes WHERE id=NEW.parent_id AND session_id=NEW.session_id)
        THEN RAISE(ABORT,'missing or cross-session parent') END;
    SELECT CASE WHEN NEW.kind='turn' AND (SELECT kind FROM nodes WHERE id=NEW.parent_id)<>'prompt'
        THEN RAISE(ABORT,'turn must finish a prompt') END;
    SELECT CASE WHEN NEW.kind IN ('prompt','checkpoint','context_import','context_compaction')
        AND (SELECT kind FROM nodes WHERE id=NEW.parent_id)='prompt'
        THEN RAISE(ABORT,'cannot append inside an unresolved prompt') END;
END;

CREATE TRIGGER nodes_immutable_update BEFORE UPDATE ON nodes BEGIN SELECT RAISE(ABORT,'nodes are immutable'); END;

CREATE TRIGGER nodes_immutable_delete BEFORE DELETE ON nodes BEGIN SELECT RAISE(ABORT,'nodes are immutable'); END;

CREATE TRIGGER inherit_node_dependencies AFTER INSERT ON nodes WHEN NEW.parent_id IS NOT NULL BEGIN
    INSERT OR IGNORE INTO node_dependencies(node_id,source_session,source_node)
        SELECT NEW.id,source_session,source_node FROM node_dependencies WHERE node_id=NEW.parent_id;
END;

CREATE TRIGGER inherit_context_derivations
AFTER INSERT ON nodes WHEN NEW.parent_id IS NOT NULL BEGIN
    INSERT OR IGNORE INTO context_derivations(
        node_id,source_session,requester,grant_id,requester_user_id
    )
    SELECT NEW.id,source_session,requester,grant_id,requester_user_id
    FROM context_derivations WHERE node_id=NEW.parent_id;
END;

CREATE TRIGGER inherit_node_materialized_facts AFTER INSERT ON nodes
WHEN NEW.parent_id IS NOT NULL
BEGIN
    INSERT OR IGNORE INTO node_materialized_facts(node_id,materialization_id,fact_json,fact_sha256,authorization_policy_id,authorization_policy_revision)
        SELECT NEW.id,materialization_id,fact_json,fact_sha256,authorization_policy_id,authorization_policy_revision
        FROM node_materialized_facts WHERE node_id=NEW.parent_id;
END;

-- Context and disclosure

CREATE TABLE context_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE context_plans (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    target_session TEXT NOT NULL REFERENCES sessions(id),
    body TEXT NOT NULL CHECK(json_valid(body)),
    digest TEXT NOT NULL CHECK(length(digest)=64),
    created_at INTEGER NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id)
);

CREATE INDEX context_plans_by_target
    ON context_plans(target_session,json_extract(body,'$.target.branch_id'));

CREATE TRIGGER context_plans_immutable_delete BEFORE DELETE ON context_plans BEGIN SELECT RAISE(ABORT,'plans are immutable'); END;

CREATE TRIGGER context_plans_immutable_update
BEFORE UPDATE ON context_plans
BEGIN SELECT RAISE(ABORT,'plans are immutable'); END;

CREATE TABLE context_operations (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    request_id TEXT NOT NULL,
    plan_id TEXT NOT NULL REFERENCES context_plans(id),
    fingerprint TEXT NOT NULL,
    turn_id INTEGER NOT NULL,
    identity_json TEXT CHECK(identity_json IS NULL OR json_valid(identity_json)),
    state TEXT NOT NULL CHECK(state IN ('started','ready','failed','cancelled','incomplete','interrupted')),
    metadata_json TEXT CHECK(metadata_json IS NULL OR json_valid(metadata_json)),
    artifact_id TEXT REFERENCES context_artifacts(id),
    error TEXT,
    created_at INTEGER NOT NULL,
    settled_at INTEGER,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    owner_process_id TEXT
    REFERENCES local_process_incarnations(process_id),
    owner_store_generation INTEGER
    CHECK(owner_store_generation IS NULL OR owner_store_generation>0),
    UNIQUE(actor,request_id),
    CHECK((state='ready' AND artifact_id IS NOT NULL) OR state<>'ready')
);

CREATE INDEX context_operations_by_local_process
    ON context_operations(owner_process_id,owner_store_generation,state);

CREATE INDEX context_operations_by_plan_state
    ON context_operations(plan_id,state);

CREATE TRIGGER context_operation_identity_immutable
BEFORE UPDATE ON context_operations
WHEN NEW.id<>OLD.id OR NEW.actor<>OLD.actor OR NEW.request_id<>OLD.request_id OR NEW.plan_id<>OLD.plan_id
 OR NEW.fingerprint<>OLD.fingerprint OR NEW.turn_id<>OLD.turn_id OR NEW.identity_json IS NOT OLD.identity_json
 OR NEW.actor_user_id IS NOT OLD.actor_user_id
BEGIN SELECT RAISE(ABORT,'operation identity immutable'); END;

CREATE TRIGGER context_operation_terminal_immutable
BEFORE UPDATE ON context_operations
WHEN OLD.state<>'started' BEGIN SELECT RAISE(ABORT,'settled operation immutable'); END;

CREATE TABLE context_artifacts (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    plan_id TEXT REFERENCES context_plans(id),
    operation_id TEXT REFERENCES context_operations(id),
    body TEXT NOT NULL CHECK(json_valid(body)),
    created_at INTEGER NOT NULL,
    owner_user_id TEXT REFERENCES users(user_id)
);

CREATE TRIGGER context_artifacts_immutable_delete BEFORE DELETE ON context_artifacts BEGIN SELECT RAISE(ABORT,'artifacts are immutable'); END;

CREATE TRIGGER context_artifacts_immutable_update
BEFORE UPDATE ON context_artifacts
WHEN NEW.id IS NOT OLD.id
 OR NEW.owner IS NOT OLD.owner
 OR NEW.plan_id IS NOT OLD.plan_id
 OR NEW.operation_id IS NOT OLD.operation_id
 OR NEW.body IS NOT OLD.body
 OR NEW.created_at IS NOT OLD.created_at
 OR OLD.owner_user_id IS NOT NULL
 OR NEW.owner_user_id IS NULL
BEGIN SELECT RAISE(ABORT,'artifacts are immutable except one-time stable-user projection'); END;

CREATE TABLE context_artifact_sources (
    artifact_id TEXT NOT NULL REFERENCES context_artifacts(id),
    session_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY(artifact_id,session_id,node_id),
    FOREIGN KEY(session_id,node_id) REFERENCES nodes(session_id,id)
);

CREATE TRIGGER context_sources_immutable_update BEFORE UPDATE ON context_artifact_sources BEGIN SELECT RAISE(ABORT,'sources are immutable'); END;

CREATE TRIGGER context_sources_immutable_delete BEFORE DELETE ON context_artifact_sources BEGIN SELECT RAISE(ABORT,'sources are immutable'); END;

CREATE TABLE node_dependencies (
    node_id TEXT NOT NULL REFERENCES nodes(id),
    source_session TEXT NOT NULL,
    source_node TEXT NOT NULL,
    PRIMARY KEY(node_id,source_session,source_node),
    FOREIGN KEY(source_session,source_node) REFERENCES nodes(session_id,id)
);

CREATE TRIGGER node_dependencies_immutable_update BEFORE UPDATE ON node_dependencies BEGIN SELECT RAISE(ABORT,'dependencies are immutable'); END;

CREATE TRIGGER node_dependencies_immutable_delete BEFORE DELETE ON node_dependencies BEGIN SELECT RAISE(ABORT,'dependencies are immutable'); END;

CREATE TABLE context_applications (
    actor TEXT NOT NULL,
    request_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    artifact_id TEXT NOT NULL REFERENCES context_artifacts(id),
    result_json TEXT NOT NULL CHECK(json_valid(result_json)),
    created_at INTEGER NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    PRIMARY KEY(actor,request_id)
);

CREATE TRIGGER context_applications_immutable_delete BEFORE DELETE ON context_applications BEGIN SELECT RAISE(ABORT,'application receipts immutable'); END;

CREATE TRIGGER context_applications_immutable_update
BEFORE UPDATE ON context_applications
BEGIN SELECT RAISE(ABORT,'application receipts immutable'); END;

CREATE TABLE context_pending (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    branch_id TEXT NOT NULL REFERENCES branches(id),
    head TEXT NOT NULL REFERENCES nodes(id),
    revision INTEGER NOT NULL,
    artifact_id TEXT NOT NULL REFERENCES context_artifacts(id),
    state TEXT NOT NULL CHECK(state IN ('pending','consumed','discarded')),
    created_at INTEGER NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id)
);

CREATE INDEX pending_by_branch ON context_pending(session_id,branch_id,state,actor_user_id);

CREATE TABLE context_private_sessions (session_id TEXT PRIMARY KEY REFERENCES sessions(id));

CREATE TABLE context_source_grants (
    session_id TEXT NOT NULL REFERENCES sessions(id),
    principal TEXT NOT NULL,
    accounts_json TEXT NOT NULL CHECK(json_valid(accounts_json)),
    grant_id TEXT NOT NULL,
    principal_user_id TEXT REFERENCES users(user_id),
    PRIMARY KEY(session_id,principal)
);

CREATE TABLE context_derivations (
    node_id TEXT NOT NULL REFERENCES nodes(id),
    source_session TEXT NOT NULL REFERENCES sessions(id),
    requester TEXT NOT NULL,
    grant_id TEXT NOT NULL,
    requester_user_id TEXT REFERENCES users(user_id),
    PRIMARY KEY(node_id,source_session,requester,grant_id)
);

CREATE TRIGGER context_derivations_immutable_delete BEFORE DELETE ON context_derivations BEGIN SELECT RAISE(ABORT,'derivations immutable'); END;

CREATE TRIGGER context_derivations_immutable_update
BEFORE UPDATE ON context_derivations
WHEN NEW.node_id IS NOT OLD.node_id
 OR NEW.source_session IS NOT OLD.source_session
 OR NEW.requester IS NOT OLD.requester
 OR NEW.grant_id IS NOT OLD.grant_id
 OR OLD.requester_user_id IS NOT NULL
 OR NEW.requester_user_id IS NULL
BEGIN SELECT RAISE(ABORT,'derivations immutable except one-time stable-user projection'); END;

CREATE TABLE context_prompt_attachments (
    prompt_node TEXT NOT NULL REFERENCES nodes(id),
    artifact_id TEXT NOT NULL REFERENCES context_artifacts(id),
    PRIMARY KEY(prompt_node,artifact_id)
);

CREATE TRIGGER prompt_context_immutable_update BEFORE UPDATE ON context_prompt_attachments BEGIN SELECT RAISE(ABORT,'prompt context immutable'); END;

CREATE TRIGGER prompt_context_immutable_delete BEFORE DELETE ON context_prompt_attachments BEGIN SELECT RAISE(ABORT,'prompt context immutable'); END;

-- Store identity and CommitLog

CREATE TABLE store_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE commit_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    store_id TEXT NOT NULL,
    tx_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64),
    entity_type TEXT NOT NULL CHECK(length(entity_type) BETWEEN 1 AND 64),
    entity_id TEXT NOT NULL CHECK(length(entity_id) BETWEEN 1 AND 160),
    actor TEXT,
    schema_version INTEGER NOT NULL CHECK(schema_version>0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json) AND length(payload_json)<=16384),
    created_at INTEGER NOT NULL
);

CREATE INDEX commit_log_by_entity ON commit_log(entity_type,entity_id,seq);

CREATE INDEX sandbox_held_source_boundary ON commit_log(entity_id)
WHERE entity_type='sandbox' AND kind='sandbox.sources.changed'
  AND json_type(payload_json,'$.held_source_boundary')='true';

CREATE INDEX commit_log_auxiliary_target
    ON commit_log(entity_id,json_extract(payload_json,'$.branch_id'),seq)
    WHERE entity_type='session' AND kind='auxiliary.started';

CREATE INDEX commit_log_auxiliary_operation
    ON commit_log(json_extract(payload_json,'$.operation_id'),kind,seq)
    WHERE entity_type='session' AND kind IN ('auxiliary.started','auxiliary.finished');

CREATE TRIGGER commit_log_immutable_update BEFORE UPDATE ON commit_log BEGIN SELECT RAISE(ABORT,'commit log immutable'); END;

CREATE TRIGGER commit_log_immutable_delete BEFORE DELETE ON commit_log BEGIN SELECT RAISE(ABORT,'commit log immutable'); END;

CREATE TABLE branch_ref_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    branch_id TEXT NOT NULL REFERENCES branches(id),
    old_head TEXT,
    old_revision INTEGER,
    new_head TEXT NOT NULL,
    new_revision INTEGER NOT NULL CHECK(new_revision>=0),
    actor TEXT NOT NULL,
    client_id TEXT,
    cause_type TEXT NOT NULL CHECK(length(cause_type) BETWEEN 1 AND 64),
    cause_id TEXT,
    committed_at INTEGER NOT NULL,
    writer_node_id TEXT,
    writer_epoch INTEGER NOT NULL DEFAULT 1 CHECK(writer_epoch>0)
);

CREATE INDEX branch_ref_events_by_branch ON branch_ref_events(branch_id,seq);

CREATE TRIGGER branch_ref_events_immutable_update BEFORE UPDATE ON branch_ref_events BEGIN SELECT RAISE(ABORT,'branch ref events immutable'); END;

CREATE TRIGGER branch_ref_events_immutable_delete BEFORE DELETE ON branch_ref_events BEGIN SELECT RAISE(ABORT,'branch ref events immutable'); END;

-- Logical model attempts and recovery

CREATE TABLE llm_operations (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    origin_branch_id TEXT NOT NULL REFERENCES branches(id),
    origin_head TEXT NOT NULL REFERENCES nodes(id),
    origin_revision INTEGER NOT NULL CHECK(origin_revision>=0),
    prompt_node TEXT REFERENCES nodes(id),
    actor TEXT NOT NULL,
    identity_json TEXT NOT NULL CHECK(json_valid(identity_json)),
    retry_policy_json TEXT NOT NULL CHECK(json_valid(retry_policy_json)),
    kind TEXT NOT NULL CHECK(kind IN ('interactive','autonomous')),
    state TEXT NOT NULL CHECK(state IN ('running','completed','failed','interrupted','needs_attention','retry_scheduled','exhausted')),
    created_at INTEGER NOT NULL,
    settled_at INTEGER,
    origin_writer_epoch INTEGER NOT NULL DEFAULT 1 CHECK(origin_writer_epoch>0),
    routing_operation_id TEXT REFERENCES routing_operations(id)
);

CREATE INDEX llm_operations_by_session ON llm_operations(session_id,created_at,id);

CREATE INDEX llm_operations_routing_operation ON llm_operations(routing_operation_id);

CREATE TABLE llm_attempts (
    id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL REFERENCES llm_operations(id),
    attempt_no INTEGER NOT NULL CHECK(attempt_no>0),
    run_id TEXT NOT NULL UNIQUE REFERENCES runs(id),
    dispatch_state TEXT NOT NULL CHECK(dispatch_state IN ('admitted','provider_started','provider_settled','unknown')),
    outcome TEXT,
    known_usage_json TEXT CHECK(known_usage_json IS NULL OR json_valid(known_usage_json)),
    started_at INTEGER NOT NULL,
    settled_at INTEGER,
    UNIQUE(operation_id,attempt_no)
);

CREATE TABLE retry_schedules (
    operation_id TEXT PRIMARY KEY REFERENCES llm_operations(id),
    generation INTEGER NOT NULL DEFAULT 1 CHECK(generation>0),
    state TEXT NOT NULL CHECK(state IN ('waiting_user','scheduled','claimed','cancelled','completed','exhausted','blocked')),
    due_at INTEGER,
    next_attempt_no INTEGER NOT NULL CHECK(next_attempt_no>1),
    claimed_by_client TEXT,
    claim_generation INTEGER,
    updated_at INTEGER NOT NULL
);

CREATE TABLE recovery_hints (
    id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL REFERENCES llm_operations(id),
    session_id TEXT NOT NULL REFERENCES sessions(id),
    branch_id TEXT NOT NULL REFERENCES branches(id),
    kind TEXT NOT NULL CHECK(kind IN ('llm_unknown','retry_available','retry_scheduled','effects_unknown','attachment_conflict')),
    severity TEXT NOT NULL CHECK(severity IN ('info','warning','blocking')),
    message TEXT NOT NULL CHECK(length(message) BETWEEN 1 AND 2048),
    action_json TEXT NOT NULL CHECK(json_valid(action_json)),
    state TEXT NOT NULL CHECK(state IN ('open','resolved','dismissed')),
    created_at INTEGER NOT NULL,
    resolved_at INTEGER
);

CREATE INDEX recovery_hints_by_session ON recovery_hints(session_id,state,created_at,id);

CREATE TABLE branch_policies (
    branch_id TEXT PRIMARY KEY REFERENCES branches(id),
    policy_kind TEXT NOT NULL CHECK(policy_kind IN ('private','collaborative','released')),
    owner_principal TEXT NOT NULL,
    policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    updated_at INTEGER NOT NULL
);

CREATE TABLE policy_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    actor TEXT NOT NULL,
    old_revision INTEGER,
    new_revision INTEGER NOT NULL,
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER policy_events_immutable_update BEFORE UPDATE ON policy_events BEGIN SELECT RAISE(ABORT,'policy events immutable'); END;

CREATE TRIGGER policy_events_immutable_delete BEFORE DELETE ON policy_events BEGIN SELECT RAISE(ABORT,'policy events immutable'); END;

-- Users, accounts and sync

CREATE TABLE users (
    user_id TEXT PRIMARY KEY,
    realm_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','suspended','deleted')),
    display_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(display_json)),
    security_epoch INTEGER NOT NULL DEFAULT 1 CHECK(security_epoch>0),
    created_at INTEGER NOT NULL
);

CREATE TABLE user_identities (
    identity_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    kind TEXT NOT NULL CHECK(kind IN ('legacy_principal','local','oidc')),
    provider_id TEXT,
    issuer TEXT,
    subject TEXT,
    normalized_login TEXT,
    external_key TEXT NOT NULL UNIQUE,
    verified_at INTEGER,
    status TEXT NOT NULL DEFAULT 'active' CHECK(status IN ('active','revoked')),
    login_verified_at INTEGER
);

CREATE UNIQUE INDEX oidc_identity_unique ON user_identities(provider_id,issuer,subject) WHERE kind='oidc';

CREATE TABLE organizations (
    organization_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    security_epoch INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL
);

CREATE TABLE workspace_memberships (
    organization_id TEXT NOT NULL REFERENCES organizations(organization_id),
    user_id TEXT NOT NULL REFERENCES users(user_id),
    role_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    policy_revision INTEGER NOT NULL DEFAULT 1,
    joined_at INTEGER NOT NULL,
    revoked_at INTEGER,
    PRIMARY KEY(organization_id,user_id)
);

CREATE TABLE roles (
    role_id TEXT PRIMARY KEY,
    organization_id TEXT REFERENCES organizations(organization_id),
    name TEXT NOT NULL,
    policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
    revision INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE local_auth_credentials (
    credential_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    kind TEXT NOT NULL CHECK(kind IN ('passkey','device_key','password_verifier')),
    public_key TEXT,
    password_hash TEXT,
    credential_counter INTEGER,
    version INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER,
    revoked_at INTEGER,
    CHECK(password_hash IS NULL OR kind='password_verifier'),
    CHECK(public_key IS NULL OR kind IN ('passkey','device_key'))
);

CREATE TABLE auth_sessions (
    session_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    credential_id TEXT REFERENCES local_auth_credentials(credential_id),
    auth_method TEXT NOT NULL,
    refresh_token_hash TEXT NOT NULL,
    rotation_family_id TEXT NOT NULL,
    issued_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at INTEGER,
    security_epoch_at_issue INTEGER NOT NULL,
    client_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(client_json)),
    rotated_to_session_id TEXT,
    rotated_at INTEGER
);

CREATE UNIQUE INDEX auth_sessions_refresh_hash_unique ON auth_sessions(refresh_token_hash);

CREATE INDEX auth_sessions_family ON auth_sessions(rotation_family_id,issued_at,session_id);

CREATE TABLE user_devices (
    device_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    device_kind TEXT NOT NULL CHECK(device_kind IN ('native','browser','mobile')),
    public_key TEXT,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    capabilities_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(capabilities_json)),
    security_epoch INTEGER NOT NULL DEFAULT 1,
    registered_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at INTEGER
);

CREATE UNIQUE INDEX user_devices_active_public_key_unique
    ON user_devices(public_key)
    WHERE public_key IS NOT NULL AND status='active';

CREATE TABLE provider_accounts (
    provider_account_id TEXT PRIMARY KEY,
    owner_user_id TEXT REFERENCES users(user_id),
    organization_id TEXT REFERENCES organizations(organization_id),
    provider_kind TEXT NOT NULL,
    account_owner TEXT NOT NULL,
    payer TEXT NOT NULL,
    credential_custody TEXT NOT NULL CHECK(credential_custody IN ('server_secret','user_device','browser_device')),
    executor_id TEXT NOT NULL,
    allowed_models_json TEXT NOT NULL CHECK(json_valid(allowed_models_json)),
    policy_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(policy_json)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked','unavailable')),
    secret_ref TEXT,
    secret_version INTEGER,
    created_at INTEGER NOT NULL,
    rotated_at INTEGER,
    revoked_at INTEGER,
    CHECK((credential_custody='server_secret' AND secret_ref IS NOT NULL) OR (credential_custody<>'server_secret' AND secret_ref IS NULL))
);

CREATE TRIGGER provider_accounts_secret_shape_insert
BEFORE INSERT ON provider_accounts
WHEN (NEW.credential_custody='server_secret' AND (NEW.secret_ref IS NULL OR NEW.secret_version IS NULL OR NEW.secret_version<=0))
  OR (NEW.credential_custody<>'server_secret' AND (NEW.secret_ref IS NOT NULL OR NEW.secret_version IS NOT NULL))
BEGIN SELECT RAISE(ABORT,'provider account secret metadata/custody mismatch'); END;

CREATE TRIGGER provider_accounts_secret_shape_update
BEFORE UPDATE ON provider_accounts
WHEN (NEW.credential_custody='server_secret' AND (NEW.secret_ref IS NULL OR NEW.secret_version IS NULL OR NEW.secret_version<=0))
  OR (NEW.credential_custody<>'server_secret' AND (NEW.secret_ref IS NOT NULL OR NEW.secret_version IS NOT NULL))
BEGIN SELECT RAISE(ABORT,'provider account secret metadata/custody mismatch'); END;

CREATE TABLE security_audit_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    audit_id TEXT NOT NULL UNIQUE,
    store_id TEXT NOT NULL,
    realm_id TEXT,
    actor_user_id TEXT REFERENCES users(user_id),
    auth_session_id TEXT,
    request_id TEXT,
    action TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT,
    outcome TEXT NOT NULL CHECK(outcome IN ('allowed','denied','failed')),
    policy_revision INTEGER,
    credential_handle_id TEXT,
    metadata_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(metadata_json) AND length(metadata_json)<=16384),
    created_at INTEGER NOT NULL,
    domain_id TEXT REFERENCES domains(domain_id)
);

CREATE TRIGGER security_audit_immutable_update BEFORE UPDATE ON security_audit_events BEGIN SELECT RAISE(ABORT,'security audit immutable'); END;

CREATE TRIGGER security_audit_immutable_delete BEFORE DELETE ON security_audit_events BEGIN SELECT RAISE(ABORT,'security audit immutable'); END;

CREATE TABLE sync_peers (
    peer_id TEXT PRIMARY KEY,
    store_id TEXT NOT NULL,
    public_key TEXT,
    trust_scope_json TEXT NOT NULL CHECK(json_valid(trust_scope_json)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    security_epoch INTEGER NOT NULL DEFAULT 1,
    last_seen_at INTEGER
);

CREATE TABLE sync_cursors (
    peer_id TEXT NOT NULL REFERENCES sync_peers(peer_id),
    source_store_id TEXT NOT NULL,
    last_applied_seq INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(peer_id,source_store_id)
);

CREATE TABLE applied_remote_events (
    event_id TEXT PRIMARY KEY,
    source_store_id TEXT NOT NULL,
    source_seq INTEGER NOT NULL,
    applied_at INTEGER NOT NULL,
    UNIQUE(source_store_id,source_seq)
);

CREATE TABLE sync_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    source_store_id TEXT NOT NULL,
    through_seq INTEGER NOT NULL,
    body_json TEXT NOT NULL CHECK(json_valid(body_json)),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER sync_snapshots_immutable_update BEFORE UPDATE ON sync_snapshots BEGIN SELECT RAISE(ABORT,'sync snapshots immutable'); END;

CREATE TRIGGER sync_snapshots_immutable_delete BEFORE DELETE ON sync_snapshots BEGIN SELECT RAISE(ABORT,'sync snapshots immutable'); END;

-- Domain, Workspace and Fleet

CREATE TABLE domains (
    domain_id TEXT PRIMARY KEY,
    authority_store_id TEXT NOT NULL,
    parent_domain_id TEXT REFERENCES domains(domain_id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 96),
    legacy_realm TEXT,
    status TEXT NOT NULL CHECK(status IN ('active','suspended','archived')),
    policy_revision INTEGER NOT NULL DEFAULT 1 CHECK(policy_revision>0),
    security_epoch INTEGER NOT NULL DEFAULT 1 CHECK(security_epoch>0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(authority_store_id,parent_domain_id,name)
);

CREATE INDEX domains_by_legacy_realm ON domains(legacy_realm) WHERE legacy_realm IS NOT NULL;

CREATE TABLE domain_memberships (
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    user_id TEXT NOT NULL REFERENCES users(user_id),
    role TEXT NOT NULL CHECK(role IN ('owner','admin','member','viewer')),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    policy_revision INTEGER NOT NULL DEFAULT 1 CHECK(policy_revision>0),
    joined_at INTEGER NOT NULL,
    revoked_at INTEGER,
    PRIMARY KEY(domain_id,user_id)
);

CREATE INDEX domain_memberships_by_user ON domain_memberships(user_id,status,domain_id);

CREATE TRIGGER domain_membership_principal_collision
BEFORE INSERT ON domain_memberships
WHEN EXISTS(
    SELECT 1 FROM domain_principals p
    WHERE p.domain_id=NEW.domain_id AND p.principal_handle=NEW.user_id
      AND NOT (p.kind='user' AND p.user_id=NEW.user_id)
)
BEGIN
    SELECT RAISE(ABORT,'domain principal handle collision');
END;

CREATE TRIGGER domain_membership_principal_register
AFTER INSERT ON domain_memberships
BEGIN
    INSERT INTO domain_principals(
        domain_id,principal_handle,kind,user_id,status,display_json,created_at,updated_at
    ) VALUES(NEW.domain_id,NEW.user_id,'user',NEW.user_id,'active','{}',NEW.joined_at,NEW.joined_at)
    ON CONFLICT(domain_id,principal_handle) DO UPDATE SET
        status='active',updated_at=excluded.updated_at
    WHERE domain_principals.kind='user' AND domain_principals.user_id=excluded.user_id;
END;

CREATE TABLE machines (
    machine_id TEXT PRIMARY KEY,
    authority_store_id TEXT NOT NULL,
    owning_domain_id TEXT REFERENCES domains(domain_id),
    node_id TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL CHECK(length(display_name) BETWEEN 1 AND 128),
    kind TEXT NOT NULL CHECK(kind IN ('local','remote')),
    key_fingerprint TEXT,
    status TEXT NOT NULL CHECK(status IN ('active','offline','revoked')),
    labels_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(labels_json)),
    capabilities_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(capabilities_json)),
    capability_revision INTEGER NOT NULL DEFAULT 1 CHECK(capability_revision>0),
    security_epoch INTEGER NOT NULL DEFAULT 1 CHECK(security_epoch>0),
    created_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at INTEGER
);

CREATE INDEX machines_by_domain ON machines(owning_domain_id,status,machine_id);

CREATE TABLE workspaces (
    workspace_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 128),
    kind TEXT NOT NULL CHECK(kind IN ('hosted','fleet_virtual')),
    origin_kind TEXT NOT NULL CHECK(origin_kind IN ('builtin_local','user_created','tool_created','peer_created','fleet_virtual')),
    host_machine_id TEXT REFERENCES machines(machine_id),
    policy_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(policy_json)),
    defaults_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(defaults_json)),
    policy_revision INTEGER NOT NULL DEFAULT 1 CHECK(policy_revision>0),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    created_by_user_id TEXT REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    UNIQUE(domain_id,name),
    CHECK((kind='hosted' AND host_machine_id IS NOT NULL) OR kind='fleet_virtual')
);

CREATE INDEX workspaces_by_domain ON workspaces(domain_id,archived_at,name,workspace_id);

CREATE TRIGGER workspace_writer_state_after_workspace_insert
AFTER INSERT ON workspaces
WHEN NOT EXISTS(
    SELECT 1 FROM workspace_replica_import_intents i
    WHERE i.workspace_id=NEW.workspace_id
)
BEGIN
  INSERT INTO workspace_writer_state(
      workspace_id,domain_id,writer_node_id,writer_epoch,authority_term,state,revision,updated_at
  ) VALUES(
      NEW.workspace_id,NEW.domain_id,
      (SELECT value FROM store_meta WHERE key='local_node_id'),
      1,
      COALESCE((SELECT current_term FROM domain_authority_sets WHERE domain_id=NEW.domain_id),0),
      'active',1,NEW.updated_at
  );
  INSERT INTO workspace_writer_events(
      event_id,workspace_id,domain_id,old_writer_node_id,old_writer_epoch,
      new_writer_node_id,new_writer_epoch,authority_term,actor,reason,created_at
  ) VALUES(
      'wwe_' || lower(hex(randomblob(16))),NEW.workspace_id,NEW.domain_id,NULL,NULL,
      (SELECT value FROM store_meta WHERE key='local_node_id'),1,
      COALESCE((SELECT current_term FROM domain_authority_sets WHERE domain_id=NEW.domain_id),0),
      'system','workspace_created',NEW.updated_at
  );
END;

CREATE TABLE peer_workspace_origins (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(workspace_id),
    source_store_id TEXT NOT NULL,
    source_domain_id TEXT NOT NULL,
    source_workspace_id TEXT NOT NULL,
    source_machine_id TEXT,
    source_display_name TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE(source_store_id,source_domain_id,source_workspace_id)
);

CREATE TABLE fleets (
    fleet_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 128),
    description TEXT,
    membership_revision INTEGER NOT NULL DEFAULT 1 CHECK(membership_revision>0),
    default_execution_policy TEXT NOT NULL DEFAULT 'all' CHECK(default_execution_policy IN ('all','selector','one','any_healthy','quorum')),
    policy_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(policy_json)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(domain_id,name)
);

CREATE INDEX fleets_by_domain ON fleets(domain_id,name,fleet_id);

CREATE TABLE fleet_members (
    fleet_id TEXT NOT NULL REFERENCES fleets(fleet_id),
    machine_id TEXT NOT NULL REFERENCES machines(machine_id),
    state TEXT NOT NULL CHECK(state IN ('active','draining','removed')),
    labels_override_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(labels_override_json)),
    joined_at INTEGER NOT NULL,
    removed_at INTEGER,
    PRIMARY KEY(fleet_id,machine_id)
);

CREATE TABLE fleet_membership_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    fleet_id TEXT NOT NULL REFERENCES fleets(fleet_id),
    membership_revision INTEGER NOT NULL CHECK(membership_revision>0),
    machine_id TEXT NOT NULL REFERENCES machines(machine_id),
    action TEXT NOT NULL CHECK(action IN ('added','draining','removed','reactivated')),
    actor TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TRIGGER fleet_membership_events_immutable_update BEFORE UPDATE ON fleet_membership_events BEGIN SELECT RAISE(ABORT,'fleet membership events immutable'); END;

CREATE TRIGGER fleet_membership_events_immutable_delete BEFORE DELETE ON fleet_membership_events BEGIN SELECT RAISE(ABORT,'fleet membership events immutable'); END;

CREATE TABLE fleet_workspaces (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(workspace_id),
    fleet_id TEXT NOT NULL REFERENCES fleets(fleet_id),
    default_target_mode TEXT NOT NULL DEFAULT 'fleet' CHECK(default_target_mode IN ('fleet','machine')),
    binding_policy_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(binding_policy_json)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0)
);

CREATE TABLE fleet_workspace_bindings (
    workspace_id TEXT NOT NULL REFERENCES fleet_workspaces(workspace_id),
    machine_id TEXT NOT NULL REFERENCES machines(machine_id),
    remote_workspace_ref TEXT,
    binding_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(binding_json)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(workspace_id,machine_id)
);

CREATE TABLE session_execution_targets (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id),
    target_kind TEXT NOT NULL CHECK(target_kind IN ('local','machine','fleet')),
    machine_id TEXT REFERENCES machines(machine_id),
    fleet_id TEXT REFERENCES fleets(fleet_id),
    target_snapshot_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(target_snapshot_json)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    updated_at INTEGER NOT NULL,
    CHECK((target_kind='local' AND machine_id IS NOT NULL AND fleet_id IS NULL)
       OR (target_kind='machine' AND machine_id IS NOT NULL AND fleet_id IS NULL)
       OR (target_kind='fleet' AND machine_id IS NULL AND fleet_id IS NOT NULL))
);

-- Peers and remote execution

CREATE TABLE awnet_peers (
    peer_id TEXT PRIMARY KEY,
    node_id TEXT NOT NULL UNIQUE,
    public_key TEXT NOT NULL,
    display_name TEXT NOT NULL,
    trust_state TEXT NOT NULL CHECK(trust_state IN ('trusted','revoked')),
    security_epoch INTEGER NOT NULL DEFAULT 1 CHECK(security_epoch>0),
    created_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at INTEGER
);

CREATE TABLE domain_federations (
    federation_id TEXT PRIMARY KEY,
    local_domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    remote_peer_id TEXT NOT NULL REFERENCES awnet_peers(peer_id),
    remote_domain_id TEXT NOT NULL,
    direction TEXT NOT NULL CHECK(direction IN ('outbound','inbound')),
    scope_json TEXT NOT NULL CHECK(json_valid(scope_json)),
    permissions_json TEXT NOT NULL CHECK(json_valid(permissions_json)),
    include_child_domains INTEGER NOT NULL DEFAULT 0 CHECK(include_child_domains IN (0,1)),
    allow_redelegation INTEGER NOT NULL DEFAULT 0 CHECK(allow_redelegation IN (0,1)),
    policy_epoch INTEGER NOT NULL DEFAULT 1 CHECK(policy_epoch>0),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX domain_federations_by_domain ON domain_federations(local_domain_id,status,federation_id);

CREATE TABLE remote_session_refs (
    ref_id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL UNIQUE,
    request_sha256 TEXT NOT NULL,
    source_workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id),
    source_session_id TEXT REFERENCES sessions(id),
    remote_peer_id TEXT NOT NULL REFERENCES awnet_peers(peer_id),
    remote_store_id TEXT,
    remote_workspace_id TEXT,
    remote_session_id TEXT,
    remote_branch_id TEXT,
    state TEXT NOT NULL CHECK(state IN ('pending','active','unknown','completed','revoked')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK(
        (state IN ('pending','unknown') AND remote_store_id IS NULL AND remote_workspace_id IS NULL AND remote_session_id IS NULL AND remote_branch_id IS NULL)
        OR
        (state IN ('active','completed','revoked') AND remote_store_id IS NOT NULL AND remote_workspace_id IS NOT NULL AND remote_session_id IS NOT NULL AND remote_branch_id IS NOT NULL)
    )
);

CREATE INDEX remote_session_refs_by_workspace
    ON remote_session_refs(source_workspace_id,state,created_at,ref_id);

CREATE INDEX remote_session_refs_by_peer
    ON remote_session_refs(remote_peer_id,state,created_at,ref_id);

CREATE TABLE remote_session_origins (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id),
    source_store_id TEXT NOT NULL,
    source_domain_id TEXT NOT NULL,
    source_workspace_id TEXT NOT NULL,
    source_session_id TEXT,
    source_branch_id TEXT,
    source_operation_id TEXT NOT NULL,
    request_sha256 TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(source_store_id,source_operation_id)
);

CREATE INDEX remote_session_origins_by_source_workspace
    ON remote_session_origins(source_store_id,source_domain_id,source_workspace_id,created_at);

CREATE TABLE fleet_operations (
    operation_id TEXT PRIMARY KEY,
    fleet_id TEXT NOT NULL REFERENCES fleets(fleet_id),
    source_workspace_id TEXT REFERENCES workspaces(workspace_id),
    request_sha256 TEXT NOT NULL,
    membership_revision INTEGER NOT NULL CHECK(membership_revision>0),
    execution_policy TEXT NOT NULL CHECK(execution_policy IN ('all','one','any_healthy','quorum')),
    state TEXT NOT NULL CHECK(state IN ('pending','running','partial','completed','unknown','revoked')),
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX fleet_operations_by_fleet
    ON fleet_operations(fleet_id,state,created_at,operation_id);

CREATE TABLE fleet_operation_members (
    operation_id TEXT NOT NULL REFERENCES fleet_operations(operation_id),
    machine_id TEXT NOT NULL REFERENCES machines(machine_id),
    ordinal INTEGER NOT NULL CHECK(ordinal>0),
    state TEXT NOT NULL CHECK(state IN ('pending','active','completed','failed','unknown','skipped')),
    remote_ref_id TEXT REFERENCES remote_session_refs(ref_id),
    result_sha256 TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(operation_id,machine_id),
    UNIQUE(operation_id,ordinal),
    UNIQUE(remote_ref_id),
    CHECK(result_sha256 IS NULL OR length(result_sha256)=64)
);

CREATE INDEX fleet_operation_members_by_state
    ON fleet_operation_members(operation_id,state,ordinal);

CREATE TABLE federation_capability_leases (
    lease_id TEXT PRIMARY KEY,
    federation_id TEXT NOT NULL REFERENCES domain_federations(federation_id),
    remote_peer_id TEXT NOT NULL REFERENCES awnet_peers(peer_id),
    issued_to_node_id TEXT NOT NULL,
    scope_json TEXT NOT NULL CHECK(json_valid(scope_json)),
    permissions_json TEXT NOT NULL CHECK(json_valid(permissions_json)),
    policy_epoch INTEGER NOT NULL CHECK(policy_epoch>0),
    domain_policy_revision INTEGER NOT NULL CHECK(domain_policy_revision>0),
    domain_security_epoch INTEGER NOT NULL CHECK(domain_security_epoch>0),
    peer_security_epoch INTEGER NOT NULL CHECK(peer_security_epoch>0),
    issued_by TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    created_at INTEGER NOT NULL,
    revoked_at INTEGER
);

CREATE INDEX federation_capability_leases_active
    ON federation_capability_leases(federation_id,status,expires_at,lease_id);

CREATE INDEX federation_capability_leases_peer
    ON federation_capability_leases(remote_peer_id,status,expires_at,lease_id);

CREATE TABLE semantic_sync_cursors (
    federation_id TEXT NOT NULL REFERENCES domain_federations(federation_id),
    source_store_id TEXT NOT NULL,
    last_source_seq INTEGER NOT NULL CHECK(last_source_seq>=0),
    last_event_id TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(federation_id,source_store_id)
);

CREATE TABLE semantic_sync_inbox (
    federation_id TEXT NOT NULL REFERENCES domain_federations(federation_id),
    source_store_id TEXT NOT NULL,
    source_seq INTEGER NOT NULL CHECK(source_seq>0),
    source_event_id TEXT NOT NULL,
    event_sha256 TEXT NOT NULL CHECK(length(event_sha256)=64),
    kind TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    actor TEXT,
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    source_created_at INTEGER NOT NULL,
    imported_at INTEGER NOT NULL,
    PRIMARY KEY(federation_id,source_store_id,source_seq),
    UNIQUE(federation_id,source_store_id,source_event_id)
);

CREATE INDEX semantic_sync_inbox_by_entity
    ON semantic_sync_inbox(federation_id,entity_type,entity_id,source_seq);

CREATE TRIGGER semantic_sync_inbox_immutable_update
BEFORE UPDATE ON semantic_sync_inbox
BEGIN SELECT RAISE(ABORT,'semantic sync inbox immutable'); END;

CREATE TRIGGER semantic_sync_inbox_immutable_delete
BEFORE DELETE ON semantic_sync_inbox
BEGIN SELECT RAISE(ABORT,'semantic sync inbox immutable'); END;

CREATE TABLE remote_session_executions (
    source_node_id TEXT NOT NULL,
    execution_id TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    branch_id TEXT NOT NULL REFERENCES branches(id),
    prompt_sha256 TEXT NOT NULL CHECK(length(prompt_sha256)=64),
    owner_request_json TEXT NOT NULL CHECK(json_valid(owner_request_json) AND length(owner_request_json)<=524288),
    state TEXT NOT NULL CHECK(state IN ('prepared','unknown','active','settled','cancelled')),
    run_id INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(source_node_id,execution_id),
    CHECK(run_id IS NULL OR run_id>0)
);

CREATE INDEX remote_session_executions_by_session
    ON remote_session_executions(session_id,state,updated_at,execution_id);

CREATE TABLE semantic_materialization_policies (
    policy_id TEXT PRIMARY KEY,
    federation_id TEXT NOT NULL REFERENCES domain_federations(federation_id),
    local_domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    source_store_id TEXT NOT NULL,
    event_kind TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revoked_at INTEGER
);

CREATE UNIQUE INDEX semantic_materialization_policy_active_selector
    ON semantic_materialization_policies(
        federation_id,source_store_id,event_kind,entity_type,entity_id
    ) WHERE status='active';

CREATE INDEX semantic_materialization_policies_by_domain
    ON semantic_materialization_policies(local_domain_id,status,created_at);

CREATE TABLE semantic_materialized_facts (
    materialization_id TEXT PRIMARY KEY,
    local_domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    federation_id TEXT NOT NULL REFERENCES domain_federations(federation_id),
    source_store_id TEXT NOT NULL,
    source_seq INTEGER NOT NULL CHECK(source_seq>0),
    source_event_id TEXT NOT NULL,
    source_event_sha256 TEXT NOT NULL CHECK(length(source_event_sha256)=64),
    source_kind TEXT NOT NULL,
    source_entity_type TEXT NOT NULL,
    source_entity_id TEXT NOT NULL,
    source_actor TEXT,
    source_payload_json TEXT NOT NULL CHECK(json_valid(source_payload_json)),
    source_created_at INTEGER NOT NULL,
    policy_id TEXT NOT NULL REFERENCES semantic_materialization_policies(policy_id),
    policy_revision INTEGER NOT NULL CHECK(policy_revision>0),
    materialized_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    materialized_at INTEGER NOT NULL,
    UNIQUE(federation_id,source_store_id,source_seq),
    UNIQUE(federation_id,source_store_id,source_event_id)
);

CREATE INDEX semantic_materialized_facts_by_entity
    ON semantic_materialized_facts(local_domain_id,source_entity_type,source_entity_id,materialized_at);

CREATE TRIGGER semantic_materialized_facts_immutable_update
BEFORE UPDATE ON semantic_materialized_facts
BEGIN SELECT RAISE(ABORT,'semantic materialized fact immutable'); END;

CREATE TRIGGER semantic_materialized_facts_immutable_delete
BEFORE DELETE ON semantic_materialized_facts
BEGIN SELECT RAISE(ABORT,'semantic materialized fact immutable'); END;

-- Domain authority and replication

CREATE TABLE domain_authority_sets (
    domain_id TEXT PRIMARY KEY REFERENCES domains(domain_id),
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    quorum INTEGER NOT NULL CHECK(quorum>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    current_term INTEGER NOT NULL DEFAULT 0 CHECK(current_term>=0),
    updated_at INTEGER NOT NULL
);

CREATE TABLE domain_authority_members (
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    node_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    state TEXT NOT NULL CHECK(state IN ('active','removed')),
    joined_at INTEGER NOT NULL,
    removed_at INTEGER,
    PRIMARY KEY(domain_id,node_id)
);

CREATE INDEX domain_authority_members_active
    ON domain_authority_members(domain_id,state,ordinal,node_id);

CREATE TABLE domain_authority_elections (
    election_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    quorum INTEGER NOT NULL CHECK(quorum>0),
    term INTEGER NOT NULL CHECK(term>0),
    candidate_node_id TEXT NOT NULL,
    requested_ttl_seconds INTEGER NOT NULL CHECK(requested_ttl_seconds BETWEEN 5 AND 300),
    state TEXT NOT NULL CHECK(state IN ('collecting','active','superseded','expired')),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    activated_at INTEGER,
    expires_at INTEGER,
    UNIQUE(domain_id,term)
);

CREATE INDEX domain_authority_elections_current
    ON domain_authority_elections(domain_id,state,term);

CREATE TABLE domain_authority_votes (
    election_id TEXT NOT NULL REFERENCES domain_authority_elections(election_id),
    voter_node_id TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    signature TEXT,
    received_at INTEGER NOT NULL,
    PRIMARY KEY(election_id,voter_node_id)
);

CREATE TRIGGER domain_authority_votes_immutable_update
BEFORE UPDATE ON domain_authority_votes
BEGIN SELECT RAISE(ABORT,'domain authority vote immutable'); END;

CREATE TRIGGER domain_authority_votes_immutable_delete
BEFORE DELETE ON domain_authority_votes
BEGIN SELECT RAISE(ABORT,'domain authority vote immutable'); END;

CREATE TABLE domain_authority_peer_grants (
    grant_id TEXT PRIMARY KEY,
    authority_domain_id TEXT NOT NULL,
    accepted_from_node_id TEXT NOT NULL,
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    quorum INTEGER NOT NULL CHECK(quorum>0),
    members_json TEXT NOT NULL CHECK(json_valid(members_json)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    accepted_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    accepted_at INTEGER NOT NULL,
    revoked_at INTEGER,
    UNIQUE(authority_domain_id,set_revision,members_sha256)
);

CREATE INDEX domain_authority_peer_grants_active
    ON domain_authority_peer_grants(authority_domain_id,status,set_revision);

CREATE TABLE domain_authority_peer_votes (
    authority_domain_id TEXT NOT NULL,
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    term INTEGER NOT NULL CHECK(term>0),
    election_id TEXT NOT NULL,
    voter_node_id TEXT NOT NULL,
    candidate_node_id TEXT NOT NULL,
    ttl_seconds INTEGER NOT NULL CHECK(ttl_seconds BETWEEN 5 AND 300),
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY(authority_domain_id,set_revision,term,voter_node_id),
    UNIQUE(authority_domain_id,election_id,voter_node_id)
);

CREATE TRIGGER domain_authority_peer_votes_immutable_update
BEFORE UPDATE ON domain_authority_peer_votes
BEGIN SELECT RAISE(ABORT,'domain authority peer vote immutable'); END;

CREATE TRIGGER domain_authority_peer_votes_immutable_delete
BEFORE DELETE ON domain_authority_peer_votes
BEGIN SELECT RAISE(ABORT,'domain authority peer vote immutable'); END;

CREATE TABLE domain_authority_replica_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    authority_domain_id TEXT NOT NULL,
    source_store_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    quorum INTEGER NOT NULL CHECK(quorum>0),
    authority_term INTEGER NOT NULL CHECK(authority_term>=0),
    through_commit_seq INTEGER NOT NULL CHECK(through_commit_seq>=0),
    snapshot_sha256 TEXT NOT NULL CHECK(length(snapshot_sha256)=64),
    body_json TEXT NOT NULL CHECK(json_valid(body_json)),
    source_signature TEXT NOT NULL,
    imported_by_grant_id TEXT NOT NULL REFERENCES domain_authority_peer_grants(grant_id),
    imported_at INTEGER NOT NULL,
    UNIQUE(authority_domain_id,source_store_id,through_commit_seq),
    UNIQUE(authority_domain_id,snapshot_sha256)
);

CREATE INDEX domain_authority_replica_snapshots_domain
    ON domain_authority_replica_snapshots(authority_domain_id,through_commit_seq,snapshot_id);

CREATE TRIGGER domain_authority_replica_snapshots_immutable_update
BEFORE UPDATE ON domain_authority_replica_snapshots
BEGIN SELECT RAISE(ABORT,'Domain authority replica snapshot immutable'); END;

CREATE TRIGGER domain_authority_replica_snapshots_immutable_delete
BEFORE DELETE ON domain_authority_replica_snapshots
BEGIN SELECT RAISE(ABORT,'Domain authority replica snapshot immutable'); END;

CREATE TABLE domain_authority_replica_heads (
    authority_domain_id TEXT PRIMARY KEY,
    snapshot_id TEXT NOT NULL REFERENCES domain_authority_replica_snapshots(snapshot_id),
    source_store_id TEXT NOT NULL,
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    through_commit_seq INTEGER NOT NULL CHECK(through_commit_seq>=0),
    status TEXT NOT NULL CHECK(status IN ('standby','promoted','superseded')),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    updated_at INTEGER NOT NULL
);

CREATE TABLE domain_authority_replica_elections (
    election_id TEXT PRIMARY KEY,
    authority_domain_id TEXT NOT NULL,
    snapshot_id TEXT NOT NULL REFERENCES domain_authority_replica_snapshots(snapshot_id),
    set_revision INTEGER NOT NULL CHECK(set_revision>0),
    members_sha256 TEXT NOT NULL CHECK(length(members_sha256)=64),
    quorum INTEGER NOT NULL CHECK(quorum>0),
    term INTEGER NOT NULL CHECK(term>0),
    candidate_node_id TEXT NOT NULL,
    requested_ttl_seconds INTEGER NOT NULL CHECK(requested_ttl_seconds BETWEEN 5 AND 300),
    state TEXT NOT NULL CHECK(state IN ('collecting','active','superseded','expired','promoted')),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    activated_at INTEGER,
    expires_at INTEGER,
    UNIQUE(authority_domain_id,term)
);

CREATE INDEX domain_authority_replica_elections_current
    ON domain_authority_replica_elections(authority_domain_id,state,term);

CREATE TABLE domain_authority_replica_votes (
    election_id TEXT NOT NULL REFERENCES domain_authority_replica_elections(election_id),
    voter_node_id TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    signature TEXT,
    received_at INTEGER NOT NULL,
    PRIMARY KEY(election_id,voter_node_id)
);

CREATE TRIGGER domain_authority_replica_votes_immutable_update
BEFORE UPDATE ON domain_authority_replica_votes
BEGIN SELECT RAISE(ABORT,'Domain authority replica vote immutable'); END;

CREATE TRIGGER domain_authority_replica_votes_immutable_delete
BEFORE DELETE ON domain_authority_replica_votes
BEGIN SELECT RAISE(ABORT,'Domain authority replica vote immutable'); END;

CREATE TABLE domain_authority_promotions (
    promotion_id TEXT PRIMARY KEY,
    authority_domain_id TEXT NOT NULL,
    snapshot_id TEXT NOT NULL REFERENCES domain_authority_replica_snapshots(snapshot_id),
    election_id TEXT NOT NULL REFERENCES domain_authority_replica_elections(election_id),
    previous_authority_store_id TEXT NOT NULL,
    promoted_authority_store_id TEXT NOT NULL,
    promoted_node_id TEXT NOT NULL,
    promoted_term INTEGER NOT NULL CHECK(promoted_term>0),
    leader_expires_at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','superseded')),
    promoted_at INTEGER NOT NULL,
    UNIQUE(authority_domain_id,promoted_term)
);

CREATE INDEX domain_authority_promotions_current
    ON domain_authority_promotions(authority_domain_id,status,promoted_term);

-- Workspace writers and replication

CREATE TABLE workspace_writer_state (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(workspace_id),
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    writer_node_id TEXT NOT NULL,
    writer_epoch INTEGER NOT NULL CHECK(writer_epoch>0),
    authority_term INTEGER NOT NULL CHECK(authority_term>=0),
    state TEXT NOT NULL CHECK(state IN ('active','read_only')),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    updated_at INTEGER NOT NULL
);

CREATE INDEX workspace_writer_state_by_domain
    ON workspace_writer_state(domain_id,state,writer_node_id,workspace_id);

CREATE TABLE workspace_writer_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id),
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    old_writer_node_id TEXT,
    old_writer_epoch INTEGER,
    new_writer_node_id TEXT NOT NULL,
    new_writer_epoch INTEGER NOT NULL CHECK(new_writer_epoch>0),
    authority_term INTEGER NOT NULL CHECK(authority_term>=0),
    actor TEXT NOT NULL,
    reason TEXT NOT NULL CHECK(length(reason) BETWEEN 1 AND 64),
    created_at INTEGER NOT NULL,
    CHECK(old_writer_epoch IS NULL OR old_writer_epoch < new_writer_epoch)
);

CREATE INDEX workspace_writer_events_by_workspace
    ON workspace_writer_events(workspace_id,seq);

CREATE TRIGGER workspace_writer_events_immutable_update
BEFORE UPDATE ON workspace_writer_events
BEGIN SELECT RAISE(ABORT,'Workspace writer event immutable'); END;

CREATE TRIGGER workspace_writer_events_immutable_delete
BEFORE DELETE ON workspace_writer_events
BEGIN SELECT RAISE(ABORT,'Workspace writer event immutable'); END;

CREATE TABLE workspace_replica_import_intents (
    workspace_id TEXT PRIMARY KEY,
    source_node_id TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE workspace_replica_origins (
    workspace_id TEXT PRIMARY KEY REFERENCES workspaces(workspace_id),
    source_domain_id TEXT NOT NULL,
    source_workspace_id TEXT NOT NULL,
    source_authority_store_id TEXT NOT NULL,
    control_node_id TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(source_authority_store_id,source_workspace_id)
);

CREATE TABLE workspace_replica_domains (
    domain_id TEXT PRIMARY KEY REFERENCES domains(domain_id),
    source_authority_store_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE workspace_replica_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id),
    source_store_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    writer_epoch INTEGER NOT NULL CHECK(writer_epoch>0),
    authority_term INTEGER NOT NULL CHECK(authority_term>=0),
    snapshot_sha256 TEXT NOT NULL CHECK(length(snapshot_sha256)=64),
    body_json TEXT NOT NULL CHECK(json_valid(body_json)),
    source_signature TEXT NOT NULL,
    imported_at INTEGER NOT NULL,
    UNIQUE(source_store_id,workspace_id,snapshot_sha256)
);

CREATE INDEX workspace_replica_snapshots_by_workspace
    ON workspace_replica_snapshots(workspace_id,writer_epoch,imported_at);

CREATE TRIGGER workspace_replica_snapshots_immutable_update
BEFORE UPDATE ON workspace_replica_snapshots
BEGIN SELECT RAISE(ABORT,'Workspace replica snapshot immutable'); END;

CREATE TRIGGER workspace_replica_snapshots_immutable_delete
BEFORE DELETE ON workspace_replica_snapshots
BEGIN SELECT RAISE(ABORT,'Workspace replica snapshot immutable'); END;

CREATE TABLE workspace_replica_divergences (
    divergence_id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id),
    session_id TEXT NOT NULL REFERENCES sessions(id),
    canonical_branch_id TEXT NOT NULL REFERENCES branches(id),
    preserved_branch_id TEXT NOT NULL REFERENCES branches(id),
    local_writer_epoch INTEGER NOT NULL CHECK(local_writer_epoch>0),
    incoming_writer_epoch INTEGER NOT NULL CHECK(incoming_writer_epoch>0),
    local_head TEXT NOT NULL REFERENCES nodes(id),
    incoming_head TEXT NOT NULL REFERENCES nodes(id),
    detected_at INTEGER NOT NULL,
    UNIQUE(workspace_id,session_id,canonical_branch_id,local_writer_epoch,local_head,incoming_writer_epoch,incoming_head)
);

CREATE TRIGGER workspace_replica_divergences_immutable_update
BEFORE UPDATE ON workspace_replica_divergences
BEGIN SELECT RAISE(ABORT,'Workspace replica divergence immutable'); END;

CREATE TRIGGER workspace_replica_divergences_immutable_delete
BEFORE DELETE ON workspace_replica_divergences
BEGIN SELECT RAISE(ABORT,'Workspace replica divergence immutable'); END;

-- Identity continuity and credential custody

CREATE TABLE identity_continuity_grants (
    grant_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    source_node_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    accepted_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    accepted_at INTEGER NOT NULL,
    revoked_at INTEGER,
    UNIQUE(domain_id,source_node_id)
);

CREATE INDEX identity_continuity_grants_active
    ON identity_continuity_grants(domain_id,status,source_node_id);

CREATE TABLE identity_continuity_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    source_store_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    domain_security_epoch INTEGER NOT NULL CHECK(domain_security_epoch>0),
    snapshot_sha256 TEXT NOT NULL CHECK(length(snapshot_sha256)=64),
    body_json TEXT NOT NULL CHECK(json_valid(body_json)),
    source_signature TEXT NOT NULL,
    imported_by_grant_id TEXT NOT NULL REFERENCES identity_continuity_grants(grant_id),
    imported_at INTEGER NOT NULL,
    UNIQUE(domain_id,source_store_id,snapshot_sha256)
);

CREATE INDEX identity_continuity_snapshots_domain
    ON identity_continuity_snapshots(domain_id,imported_at,snapshot_id);

CREATE TRIGGER identity_continuity_snapshots_immutable_update
BEFORE UPDATE ON identity_continuity_snapshots
BEGIN SELECT RAISE(ABORT,'identity continuity snapshot immutable'); END;

CREATE TRIGGER identity_continuity_snapshots_immutable_delete
BEFORE DELETE ON identity_continuity_snapshots
BEGIN SELECT RAISE(ABORT,'identity continuity snapshot immutable'); END;

CREATE TABLE portable_identity_bindings (
    binding_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id),
    user_id TEXT NOT NULL REFERENCES users(user_id),
    source_store_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('device_key','oidc')),
    binding_key TEXT NOT NULL,
    device_id TEXT,
    public_key TEXT,
    provider_id TEXT,
    issuer TEXT,
    subject TEXT,
    user_security_epoch INTEGER NOT NULL CHECK(user_security_epoch>0),
    domain_security_epoch INTEGER NOT NULL CHECK(domain_security_epoch>0),
    verified_at INTEGER,
    binding_sha256 TEXT NOT NULL CHECK(length(binding_sha256)=64),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    imported_at INTEGER NOT NULL,
    UNIQUE(domain_id,kind,binding_key),
    CHECK((kind='device_key' AND device_id IS NOT NULL AND public_key IS NOT NULL AND issuer IS NULL AND subject IS NULL)
       OR (kind='oidc' AND issuer IS NOT NULL AND subject IS NOT NULL AND public_key IS NULL))
);

CREATE INDEX portable_identity_bindings_user
    ON portable_identity_bindings(domain_id,user_id,status,kind,binding_id);

CREATE INDEX portable_identity_bindings_source
    ON portable_identity_bindings(domain_id,source_node_id,status,binding_id);

CREATE TABLE auth_token_families (
    family_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    credential_id TEXT REFERENCES local_auth_credentials(credential_id),
    portable_binding_id TEXT REFERENCES portable_identity_bindings(binding_id),
    auth_method TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    current_session_id TEXT,
    security_epoch_at_issue INTEGER NOT NULL CHECK(security_epoch_at_issue>0),
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    last_rotated_at INTEGER,
    reuse_detected_at INTEGER,
    revoked_at INTEGER,
    client_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(client_json)),
    oidc_identity_id TEXT REFERENCES user_identities(identity_id)
);

CREATE INDEX auth_token_families_user ON auth_token_families(user_id,status,expires_at,family_id);

CREATE TABLE provider_account_grants (
    provider_account_id TEXT NOT NULL REFERENCES provider_accounts(provider_account_id),
    user_id TEXT NOT NULL REFERENCES users(user_id),
    role TEXT NOT NULL CHECK(role IN ('use','admin')),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    created_at INTEGER NOT NULL,
    revoked_at INTEGER,
    PRIMARY KEY(provider_account_id,user_id)
);

CREATE INDEX provider_account_grants_user
    ON provider_account_grants(user_id,status,provider_account_id);

CREATE TABLE provider_secret_versions (
    provider_account_id TEXT NOT NULL REFERENCES provider_accounts(provider_account_id),
    version INTEGER NOT NULL CHECK(version>0),
    secret_ref TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','superseded','revoked','unavailable')),
    created_by_user_id TEXT REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    retired_at INTEGER,
    PRIMARY KEY(provider_account_id,version),
    UNIQUE(secret_ref)
);

CREATE INDEX provider_secret_versions_status
    ON provider_secret_versions(provider_account_id,status,version);

CREATE TABLE oidc_providers (
    provider_id TEXT PRIMARY KEY,
    issuer TEXT NOT NULL UNIQUE,
    client_id TEXT NOT NULL,
    client_auth_method TEXT NOT NULL CHECK(client_auth_method IN ('none','client_secret_post','client_secret_basic')),
    scopes_json TEXT NOT NULL CHECK(json_valid(scopes_json)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked','unavailable')),
    client_secret_ref TEXT,
    client_secret_version INTEGER,
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    rotated_at INTEGER,
    revoked_at INTEGER,
    CHECK((client_auth_method='none' AND client_secret_ref IS NULL AND client_secret_version IS NULL)
       OR (client_auth_method<>'none' AND client_secret_ref IS NOT NULL AND client_secret_version>0))
);

CREATE TABLE oidc_provider_secret_versions (
    provider_id TEXT NOT NULL REFERENCES oidc_providers(provider_id),
    version INTEGER NOT NULL CHECK(version>0),
    secret_ref TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK(status IN ('active','superseded','revoked','unavailable')),
    created_by_user_id TEXT REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    retired_at INTEGER,
    PRIMARY KEY(provider_id,version)
);

CREATE TABLE oauth_connector_accounts (
    connector_id TEXT PRIMARY KEY,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id),
    authorization_endpoint TEXT NOT NULL,
    token_endpoint TEXT NOT NULL,
    client_id TEXT NOT NULL,
    client_auth_method TEXT NOT NULL CHECK(client_auth_method IN ('none','client_secret_post','client_secret_basic')),
    requested_scopes_json TEXT NOT NULL CHECK(json_valid(requested_scopes_json)),
    granted_scopes_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(granted_scopes_json)),
    status TEXT NOT NULL CHECK(status IN ('configured','active','revoked','unavailable')),
    client_secret_ref TEXT,
    client_secret_version INTEGER,
    token_ref TEXT,
    token_version INTEGER,
    access_expires_at INTEGER,
    created_at INTEGER NOT NULL,
    rotated_at INTEGER,
    revoked_at INTEGER,
    CHECK((client_auth_method='none' AND client_secret_ref IS NULL AND client_secret_version IS NULL)
       OR (client_auth_method<>'none' AND client_secret_ref IS NOT NULL AND client_secret_version>0)),
    CHECK((token_ref IS NULL AND token_version IS NULL) OR (token_ref IS NOT NULL AND token_version>0))
);

CREATE INDEX oauth_connector_owner ON oauth_connector_accounts(owner_user_id,status,connector_id);

CREATE TABLE oauth_connector_client_secret_versions (
    connector_id TEXT NOT NULL REFERENCES oauth_connector_accounts(connector_id),
    version INTEGER NOT NULL CHECK(version>0),
    secret_ref TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK(status IN ('active','superseded','revoked','unavailable')),
    created_at INTEGER NOT NULL,
    retired_at INTEGER,
    PRIMARY KEY(connector_id,version)
);

CREATE TABLE oauth_connector_token_versions (
    connector_id TEXT NOT NULL REFERENCES oauth_connector_accounts(connector_id),
    version INTEGER NOT NULL CHECK(version>0),
    token_ref TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK(status IN ('active','superseded','revoked','unavailable')),
    granted_scopes_json TEXT NOT NULL CHECK(json_valid(granted_scopes_json)),
    access_expires_at INTEGER,
    created_at INTEGER NOT NULL,
    retired_at INTEGER,
    PRIMARY KEY(connector_id,version)
);

-- Materialized context

CREATE TABLE materialized_context_projections (
    projection_id TEXT PRIMARY KEY,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    request_id TEXT NOT NULL,
    request_sha256 TEXT NOT NULL CHECK(length(request_sha256)=64),
    target_session_id TEXT NOT NULL REFERENCES sessions(id),
    target_branch_id TEXT NOT NULL REFERENCES branches(id),
    target_head TEXT NOT NULL REFERENCES nodes(id),
    target_revision INTEGER NOT NULL CHECK(target_revision>=0),
    artifact_id TEXT NOT NULL UNIQUE REFERENCES context_artifacts(id),
    created_at INTEGER NOT NULL,
    UNIQUE(actor_user_id,request_id)
);

CREATE TRIGGER materialized_context_projections_immutable_update
BEFORE UPDATE ON materialized_context_projections
BEGIN SELECT RAISE(ABORT,'materialized context projections are immutable'); END;

CREATE TRIGGER materialized_context_projections_immutable_delete
BEFORE DELETE ON materialized_context_projections
BEGIN SELECT RAISE(ABORT,'materialized context projections are immutable'); END;

CREATE TABLE context_artifact_materialized_facts (
    artifact_id TEXT NOT NULL REFERENCES context_artifacts(id),
    materialization_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    fact_json TEXT NOT NULL CHECK(json_valid(fact_json)),
    fact_sha256 TEXT NOT NULL CHECK(length(fact_sha256)=64),
    authorization_policy_id TEXT NOT NULL,
    authorization_policy_revision INTEGER NOT NULL CHECK(authorization_policy_revision>0),
    PRIMARY KEY(artifact_id,materialization_id),
    UNIQUE(artifact_id,ordinal)
);

CREATE TRIGGER context_artifact_materialized_facts_immutable_update
BEFORE UPDATE ON context_artifact_materialized_facts
BEGIN SELECT RAISE(ABORT,'materialized context fact links are immutable'); END;

CREATE TRIGGER context_artifact_materialized_facts_immutable_delete
BEFORE DELETE ON context_artifact_materialized_facts
BEGIN SELECT RAISE(ABORT,'materialized context fact links are immutable'); END;

CREATE TABLE node_materialized_facts (
    node_id TEXT NOT NULL REFERENCES nodes(id),
    materialization_id TEXT NOT NULL,
    fact_json TEXT NOT NULL CHECK(json_valid(fact_json)),
    fact_sha256 TEXT NOT NULL CHECK(length(fact_sha256)=64),
    authorization_policy_id TEXT NOT NULL,
    authorization_policy_revision INTEGER NOT NULL CHECK(authorization_policy_revision>0),
    PRIMARY KEY(node_id,materialization_id)
);

CREATE TRIGGER node_materialized_facts_immutable_update
BEFORE UPDATE ON node_materialized_facts
BEGIN SELECT RAISE(ABORT,'node materialized fact provenance is immutable'); END;

CREATE TRIGGER node_materialized_facts_immutable_delete
BEFORE DELETE ON node_materialized_facts
BEGIN SELECT RAISE(ABORT,'node materialized fact provenance is immutable'); END;

-- Local coordination

CREATE TABLE local_process_incarnations (
    process_id TEXT PRIMARY KEY,
    store_id TEXT NOT NULL,
    store_generation INTEGER NOT NULL CHECK(store_generation>0),
    process_nonce TEXT NOT NULL UNIQUE,
    process_kind TEXT NOT NULL CHECK(process_kind IN ('owner_lock','trusted_local')),
    os_pid INTEGER NOT NULL CHECK(os_pid>0),
    state TEXT NOT NULL CHECK(state IN ('active','stopped','fenced')),
    started_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    lease_expires_at INTEGER,
    stopped_at INTEGER,
    CHECK((process_kind='owner_lock' AND lease_expires_at IS NULL) OR
          (process_kind='trusted_local' AND lease_expires_at IS NOT NULL))
);

CREATE INDEX local_process_incarnations_active
    ON local_process_incarnations(store_generation,state,lease_expires_at,process_id);

CREATE TABLE local_coordination_leases (
    scope_kind TEXT NOT NULL CHECK(scope_kind IN ('write','execution')),
    scope_key TEXT NOT NULL CHECK(length(scope_key) BETWEEN 1 AND 512),
    holder_process_id TEXT NOT NULL REFERENCES local_process_incarnations(process_id),
    store_generation INTEGER NOT NULL CHECK(store_generation>0),
    generation INTEGER NOT NULL CHECK(generation>0),
    state TEXT NOT NULL CHECK(state IN ('active','released','hazard')),
    run_id TEXT,
    expires_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(scope_kind,scope_key)
);

CREATE INDEX local_coordination_leases_holder
    ON local_coordination_leases(holder_process_id,state,scope_kind);

CREATE TABLE local_maintenance_lease (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    holder_process_id TEXT REFERENCES local_process_incarnations(process_id),
    store_generation INTEGER,
    generation INTEGER NOT NULL DEFAULT 0 CHECK(generation>=0),
    purpose TEXT CHECK(purpose IN ('backup','restore','maintenance')),
    state TEXT NOT NULL CHECK(state IN ('idle','active')),
    expires_at INTEGER,
    updated_at INTEGER NOT NULL,
    CHECK((state='idle' AND holder_process_id IS NULL AND store_generation IS NULL
                         AND purpose IS NULL AND expires_at IS NULL)
       OR (state='active' AND holder_process_id IS NOT NULL
                           AND store_generation IS NOT NULL
                           AND purpose IS NOT NULL AND expires_at IS NOT NULL))
);

CREATE TABLE local_coordination_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    store_id TEXT NOT NULL,
    store_generation INTEGER NOT NULL CHECK(store_generation>0),
    process_id TEXT,
    kind TEXT NOT NULL,
    scope_kind TEXT,
    scope_key TEXT,
    lease_generation INTEGER,
    payload_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(payload_json) AND length(payload_json)<=16384),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER local_coordination_events_immutable_update
BEFORE UPDATE ON local_coordination_events
BEGIN SELECT RAISE(ABORT,'local coordination events immutable'); END;

CREATE TRIGGER local_coordination_events_immutable_delete
BEFORE DELETE ON local_coordination_events
BEGIN SELECT RAISE(ABORT,'local coordination events immutable'); END;

-- Shared drafts

CREATE TABLE session_draft_policies (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK(mode IN ('off','auto','on')),
    revision INTEGER NOT NULL CHECK(revision>=1),
    updated_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    updated_at INTEGER NOT NULL
);

CREATE TABLE session_draft_grants (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users(user_id),
    can_read INTEGER NOT NULL CHECK(can_read IN (0,1)),
    can_edit INTEGER NOT NULL CHECK(can_edit IN (0,1)),
    can_submit INTEGER NOT NULL CHECK(can_submit IN (0,1)),
    can_manage INTEGER NOT NULL CHECK(can_manage IN (0,1)),
    presence_read INTEGER NOT NULL CHECK(presence_read IN (0,1)),
    scope_revision INTEGER NOT NULL CHECK(scope_revision>=1),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,user_id)
);

CREATE INDEX session_draft_grants_by_user
    ON session_draft_grants(user_id,status,session_id);

CREATE TABLE shared_drafts (
    draft_id TEXT NOT NULL,
    generation INTEGER NOT NULL CHECK(generation>=1),
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    state TEXT NOT NULL CHECK(state IN ('active','sealed','admitted','rejected','abandoned')),
    document_epoch INTEGER NOT NULL CHECK(document_epoch>=1),
    accepted_revision INTEGER NOT NULL CHECK(accepted_revision>=0),
    metadata_revision INTEGER NOT NULL CHECK(metadata_revision>=1),
    audience_scope_revision INTEGER NOT NULL CHECK(audience_scope_revision>=1),
    target_head TEXT NOT NULL REFERENCES nodes(id),
    target_branch_revision INTEGER NOT NULL CHECK(target_branch_revision>=0),
    update_v1 BLOB NOT NULL,
    text_utf8 BLOB NOT NULL,
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(draft_id,generation)
);

CREATE UNIQUE INDEX one_active_shared_draft_per_branch
    ON shared_drafts(session_id,branch_id) WHERE state='active';

CREATE INDEX shared_drafts_by_session
    ON shared_drafts(session_id,branch_id,generation DESC);

CREATE TABLE shared_draft_updates (
    draft_id TEXT NOT NULL,
    generation INTEGER NOT NULL,
    accepted_revision INTEGER NOT NULL CHECK(accepted_revision>=1),
    update_id TEXT NOT NULL,
    contributor_user_id TEXT NOT NULL REFERENCES users(user_id),
    update_v1 BLOB NOT NULL,
    accepted_at INTEGER NOT NULL,
    PRIMARY KEY(draft_id,generation,accepted_revision),
    UNIQUE(draft_id,generation,update_id),
    FOREIGN KEY(draft_id,generation) REFERENCES shared_drafts(draft_id,generation) ON DELETE CASCADE
);

CREATE INDEX shared_draft_updates_by_contributor
    ON shared_draft_updates(contributor_user_id,accepted_at);

CREATE TABLE shared_draft_submissions (
    submission_id TEXT PRIMARY KEY,
    draft_id TEXT NOT NULL,
    generation INTEGER NOT NULL,
    accepted_revision INTEGER NOT NULL,
    metadata_revision INTEGER NOT NULL,
    target_head TEXT NOT NULL REFERENCES nodes(id),
    target_branch_revision INTEGER NOT NULL,
    candidate_text_utf8 BLOB NOT NULL,
    candidate_update_v1 BLOB NOT NULL,
    candidate_sha256 TEXT NOT NULL CHECK(length(candidate_sha256)=64),
    submitted_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    contributor_user_ids_json TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('sealed','admitted','rejected')),
    prompt_request_id TEXT,
    admitted_node_id TEXT REFERENCES nodes(id),
    rejection_code TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(draft_id,generation),
    FOREIGN KEY(draft_id,generation) REFERENCES shared_drafts(draft_id,generation) ON DELETE CASCADE
);

CREATE UNIQUE INDEX shared_draft_submissions_by_prompt_request
    ON shared_draft_submissions(prompt_request_id)
    WHERE prompt_request_id IS NOT NULL;

-- Pipelines

CREATE TABLE pipelines (
    id TEXT PRIMARY KEY,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id),
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','archived')),
    created_at INTEGER NOT NULL,
    UNIQUE(owner_user_id,name)
);

CREATE TABLE pipeline_revisions (
    revision_id TEXT PRIMARY KEY,
    pipeline_id TEXT NOT NULL REFERENCES pipelines(id) ON DELETE CASCADE,
    revision_no INTEGER NOT NULL CHECK(revision_no>=1),
    definition_sha256 TEXT NOT NULL CHECK(length(definition_sha256)=64),
    definition_json TEXT NOT NULL,
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    UNIQUE(pipeline_id,revision_no),
    UNIQUE(pipeline_id,definition_sha256)
);

CREATE TRIGGER pipeline_revisions_immutable_update
BEFORE UPDATE ON pipeline_revisions BEGIN
    SELECT RAISE(ABORT,'pipeline revisions are immutable');
END;

CREATE TRIGGER pipeline_revisions_immutable_delete
BEFORE DELETE ON pipeline_revisions BEGIN
    SELECT RAISE(ABORT,'pipeline revisions are immutable');
END;

CREATE TABLE pipeline_bindings (
    id TEXT PRIMARY KEY,
    pipeline_id TEXT NOT NULL REFERENCES pipelines(id) ON DELETE CASCADE,
    revision_id TEXT NOT NULL REFERENCES pipeline_revisions(revision_id),
    scope_kind TEXT NOT NULL CHECK(scope_kind IN ('user','session')),
    scope_user_id TEXT REFERENCES users(user_id),
    scope_session_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK(mode IN ('gate','transform','observer','task')),
    trigger_kind TEXT NOT NULL CHECK(trigger_kind='manual'),
    revision INTEGER NOT NULL CHECK(revision>=1),
    status TEXT NOT NULL CHECK(status IN ('active','disabled')),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK(
      (scope_kind='user' AND scope_user_id IS NOT NULL AND scope_session_id IS NULL) OR
      (scope_kind='session' AND scope_user_id IS NULL AND scope_session_id IS NOT NULL)
    )
);

CREATE INDEX pipeline_bindings_user ON pipeline_bindings(scope_user_id,status,mode,trigger_kind);

CREATE INDEX pipeline_bindings_session ON pipeline_bindings(scope_session_id,status,mode,trigger_kind);

CREATE TABLE pipeline_runs (
    id TEXT PRIMARY KEY,
    pipeline_id TEXT NOT NULL REFERENCES pipelines(id),
    revision_id TEXT NOT NULL REFERENCES pipeline_revisions(revision_id),
    binding_id TEXT REFERENCES pipeline_bindings(id),
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    session_id TEXT REFERENCES sessions(id),
    branch_id TEXT REFERENCES branches(id),
    request_id TEXT NOT NULL,
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint)=64),
    state TEXT NOT NULL CHECK(state IN ('admitted','running_external','waiting_approval','completed','failed','cancelled')),
    run_revision INTEGER NOT NULL CHECK(run_revision>=1),
    next_step_index INTEGER NOT NULL CHECK(next_step_index>=0),
    input_utf8 BLOB NOT NULL,
    current_utf8 BLOB NOT NULL,
    output_utf8 BLOB,
    deadline_at INTEGER NOT NULL,
    failure_code TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(actor_user_id,request_id)
);

CREATE INDEX pipeline_runs_actor_state ON pipeline_runs(actor_user_id,state,updated_at);

CREATE INDEX pipeline_runs_pipeline ON pipeline_runs(pipeline_id,revision_id,created_at);

CREATE TABLE pipeline_step_attempts (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES pipeline_runs(id) ON DELETE CASCADE,
    step_index INTEGER NOT NULL CHECK(step_index>=0),
    step_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('check','transform','approval','agent','emit')),
    state TEXT NOT NULL CHECK(state IN ('started','waiting_approval','completed','failed')),
    input_sha256 TEXT NOT NULL CHECK(length(input_sha256)=64),
    output_sha256 TEXT CHECK(output_sha256 IS NULL OR length(output_sha256)=64),
    receipt_json TEXT,
    started_at INTEGER NOT NULL,
    settled_at INTEGER,
    agent_session_id TEXT REFERENCES sessions(id) ON DELETE RESTRICT,
    agent_branch_id TEXT REFERENCES branches(id) ON DELETE RESTRICT
    CHECK((agent_session_id IS NULL)=(agent_branch_id IS NULL)), agent_prompt_sha256 TEXT
    CHECK((agent_session_id IS NULL AND agent_prompt_sha256 IS NULL)
       OR (agent_session_id IS NOT NULL AND agent_prompt_sha256 IS NOT NULL AND length(agent_prompt_sha256)=64
           AND agent_prompt_sha256 NOT GLOB '*[^0-9a-f]*')),
    native_run_id TEXT REFERENCES runs(id) ON DELETE RESTRICT
    CHECK(native_run_id IS NULL OR agent_session_id IS NOT NULL),
    UNIQUE(run_id,step_index)
);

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

CREATE TABLE pipeline_approvals (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES pipeline_runs(id) ON DELETE CASCADE,
    step_attempt_id TEXT NOT NULL REFERENCES pipeline_step_attempts(id) ON DELETE CASCADE,
    message TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('waiting','approved','denied')),
    requested_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    decided_by_user_id TEXT REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    decided_at INTEGER,
    UNIQUE(run_id,step_attempt_id)
);

-- Routing

CREATE TABLE routing_strategies (
    id TEXT PRIMARY KEY,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id),
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','archived')),
    created_at INTEGER NOT NULL,
    UNIQUE(owner_user_id,name)
);

CREATE TABLE routing_strategy_revisions (
    revision_id TEXT PRIMARY KEY,
    strategy_id TEXT NOT NULL REFERENCES routing_strategies(id) ON DELETE CASCADE,
    revision_no INTEGER NOT NULL CHECK(revision_no>=1),
    definition_sha256 TEXT NOT NULL CHECK(length(definition_sha256)=64),
    definition_json TEXT NOT NULL CHECK(json_valid(definition_json) AND length(definition_json)<=262144),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    UNIQUE(strategy_id,revision_no),
    UNIQUE(strategy_id,definition_sha256)
);

CREATE TRIGGER routing_strategy_revisions_immutable_update
BEFORE UPDATE ON routing_strategy_revisions BEGIN
    SELECT RAISE(ABORT,'routing strategy revisions are immutable');
END;

CREATE TRIGGER routing_strategy_revisions_immutable_delete
BEFORE DELETE ON routing_strategy_revisions BEGIN
    SELECT RAISE(ABORT,'routing strategy revisions are immutable');
END;

CREATE TABLE routing_bindings (
    id TEXT PRIMARY KEY,
    strategy_id TEXT NOT NULL REFERENCES routing_strategies(id) ON DELETE CASCADE,
    revision_id TEXT NOT NULL REFERENCES routing_strategy_revisions(revision_id),
    scope_kind TEXT NOT NULL CHECK(scope_kind IN ('user','session')),
    scope_user_id TEXT REFERENCES users(user_id),
    scope_session_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK(length(role) BETWEEN 1 AND 64),
    revision INTEGER NOT NULL CHECK(revision>=1),
    status TEXT NOT NULL CHECK(status IN ('active','disabled')),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK(
      (scope_kind='user' AND scope_user_id IS NOT NULL AND scope_session_id IS NULL) OR
      (scope_kind='session' AND scope_user_id IS NULL AND scope_session_id IS NOT NULL)
    )
);

CREATE UNIQUE INDEX routing_bindings_active_user
    ON routing_bindings(scope_user_id,role)
    WHERE scope_kind='user' AND status='active';

CREATE UNIQUE INDEX routing_bindings_active_session
    ON routing_bindings(scope_session_id,role)
    WHERE scope_kind='session' AND status='active';

CREATE INDEX routing_bindings_strategy ON routing_bindings(strategy_id,revision_id,status);

CREATE TABLE routing_operations (
    id TEXT PRIMARY KEY,
    strategy_id TEXT NOT NULL REFERENCES routing_strategies(id),
    revision_id TEXT NOT NULL REFERENCES routing_strategy_revisions(revision_id),
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    branch_head TEXT NOT NULL,
    branch_revision INTEGER NOT NULL CHECK(branch_revision>=0),
    role TEXT NOT NULL CHECK(length(role) BETWEEN 1 AND 64),
    lineage TEXT NOT NULL CHECK(length(lineage) BETWEEN 1 AND 128),
    mode TEXT NOT NULL CHECK(mode IN ('fixed','route_once','route_each_prompt')),
    selection_source TEXT NOT NULL CHECK(selection_source IN ('fixed','affinity','classifier')),
    input_sha256 TEXT NOT NULL CHECK(length(input_sha256)=64),
    candidate_ids_sha256 TEXT NOT NULL CHECK(length(candidate_ids_sha256)=64),
    state TEXT NOT NULL CHECK(state IN ('admitted','classifier_started','selected','failed','cancelled','unknown_external_effect','conflict')),
    selected_target_id TEXT,
    working_identity_json TEXT CHECK(working_identity_json IS NULL OR (json_valid(working_identity_json) AND length(working_identity_json)<=16384)),
    consumed_at INTEGER,
    error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK((state='selected' AND selected_target_id IS NOT NULL) OR state<>'selected')
);

CREATE INDEX routing_operations_actor_state ON routing_operations(actor_user_id,state,updated_at);

CREATE INDEX routing_operations_session ON routing_operations(session_id,branch_id,created_at);

CREATE TABLE routing_attempts (
    id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL UNIQUE REFERENCES routing_operations(id) ON DELETE CASCADE,
    attempt_no INTEGER NOT NULL CHECK(attempt_no=1),
    classifier_identity_json TEXT NOT NULL CHECK(json_valid(classifier_identity_json) AND length(classifier_identity_json)<=16384),
    state TEXT NOT NULL CHECK(state IN ('started','completed','failed','cancelled','unknown_external_effect')),
    metadata_json TEXT CHECK(metadata_json IS NULL OR (json_valid(metadata_json) AND length(metadata_json)<=32768)),
    selected_target_id TEXT,
    error TEXT,
    owner_process_id TEXT NOT NULL REFERENCES local_process_incarnations(process_id),
    owner_store_generation INTEGER NOT NULL CHECK(owner_store_generation>0),
    started_at INTEGER NOT NULL,
    settled_at INTEGER,
    CHECK((state='started' AND settled_at IS NULL) OR (state<>'started' AND settled_at IS NOT NULL))
);

CREATE INDEX routing_attempts_owner ON routing_attempts(owner_process_id,owner_store_generation,state);

CREATE TABLE routing_affinities (
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK(length(role) BETWEEN 1 AND 64),
    lineage TEXT NOT NULL CHECK(length(lineage) BETWEEN 1 AND 128),
    strategy_revision_id TEXT NOT NULL REFERENCES routing_strategy_revisions(revision_id),
    target_id TEXT NOT NULL CHECK(length(target_id) BETWEEN 1 AND 128),
    established_operation_id TEXT NOT NULL REFERENCES routing_operations(id),
    revision INTEGER NOT NULL CHECK(revision>=1),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(actor_user_id,session_id,branch_id,role,lineage)
);

CREATE INDEX routing_affinities_strategy ON routing_affinities(strategy_revision_id,target_id);

-- Delegation and teams

CREATE TABLE subagent_sessions (
    id TEXT PRIMARY KEY,
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_head TEXT NOT NULL REFERENCES nodes(id),
    parent_branch_revision INTEGER NOT NULL CHECK(parent_branch_revision>=0),
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    child_session_id TEXT NOT NULL UNIQUE REFERENCES sessions(id) ON DELETE CASCADE,
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    mode TEXT NOT NULL CHECK(mode IN ('foreground','background')),
    state TEXT NOT NULL CHECK(state IN ('admitted','running','completed','failed','cancelled','interrupted')),
    task_sha256 TEXT NOT NULL CHECK(length(task_sha256)=64),
    invocation_identity_json TEXT NOT NULL
        CHECK(json_valid(invocation_identity_json) AND length(invocation_identity_json)<=16384),
    tool_mode TEXT NOT NULL CHECK(tool_mode IN ('off','read-only','workspace','trusted')),
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    settled_at INTEGER,
    error TEXT,
    delegation_root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    delegation_allocation_id TEXT NOT NULL UNIQUE REFERENCES delegation_child_allocations(id) ON DELETE CASCADE,
    recursive_depth INTEGER NOT NULL CHECK(recursive_depth BETWEEN 1 AND 4),
    CHECK(
      (state='admitted' AND started_at IS NULL AND settled_at IS NULL) OR
      (state='running' AND started_at IS NOT NULL AND settled_at IS NULL) OR
      (state IN ('completed','failed','cancelled','interrupted')
       AND started_at IS NOT NULL AND settled_at IS NOT NULL)
    )
);

CREATE INDEX subagent_sessions_parent
    ON subagent_sessions(parent_session_id,parent_branch_id,created_at);

CREATE INDEX subagent_sessions_state
    ON subagent_sessions(state,created_at);

CREATE INDEX subagent_sessions_recursive_depth
    ON subagent_sessions(delegation_root_id,recursive_depth,created_at);

CREATE TRIGGER subagent_sessions_delegation_immutable
BEFORE UPDATE OF delegation_root_id,delegation_allocation_id ON subagent_sessions
BEGIN
  SELECT RAISE(ABORT,'subagent delegation linkage is immutable');
END;

CREATE TRIGGER subagent_sessions_recursive_lineage_insert
BEFORE INSERT ON subagent_sessions
BEGIN
  SELECT CASE WHEN NOT EXISTS(
    SELECT 1 FROM delegation_child_allocations a
    WHERE a.id=NEW.delegation_allocation_id
      AND a.root_id=NEW.delegation_root_id
      AND a.recursive_depth=NEW.recursive_depth
  ) THEN RAISE(ABORT,'subagent recursive depth does not match allocation') END;
END;

CREATE TRIGGER subagent_sessions_recursive_depth_immutable
BEFORE UPDATE OF recursive_depth ON subagent_sessions
BEGIN
  SELECT RAISE(ABORT,'subagent recursive depth is immutable');
END;

CREATE TRIGGER subagent_sessions_selected_identity
BEFORE INSERT ON subagent_sessions
WHEN EXISTS(
  SELECT 1
  FROM delegation_child_allocations a
  JOIN delegation_roots r ON r.id=a.root_id
  WHERE a.id=NEW.delegation_allocation_id
    AND r.child_routing_revision_id IS NOT NULL
    AND (
      a.selected_identity_json IS NULL OR
      a.routing_operation_id IS NULL OR
      a.routing_target_id IS NULL OR
      a.routing_selection_source NOT IN ('fixed','affinity','classifier') OR
      a.selected_identity_json<>NEW.invocation_identity_json
    )
)
BEGIN
  SELECT RAISE(ABORT,'routed child Session identity does not match selected route');
END;

CREATE TABLE subagent_execution_bindings (
    id TEXT PRIMARY KEY,
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    kind TEXT NOT NULL CHECK(kind='managed_worktree'),
    tool_mode TEXT NOT NULL CHECK(tool_mode IN ('read-only','workspace')),
    parent_repo_root BLOB NOT NULL CHECK(length(parent_repo_root)>0 AND length(parent_repo_root)<=16384),
    execution_root BLOB NOT NULL UNIQUE CHECK(length(execution_root)>0 AND length(execution_root)<=16384),
    base_revision TEXT NOT NULL CHECK(length(base_revision) IN (40,64)),
    state TEXT NOT NULL CHECK(state IN ('planned','ready','bound','cleanup_planned','unknown','removed')),
    child_session_id TEXT UNIQUE REFERENCES sessions(id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    ready_at INTEGER,
    bound_at INTEGER,
    cleanup_started_at INTEGER,
    removed_at INTEGER,
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    delegation_root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    delegation_allocation_id TEXT NOT NULL UNIQUE REFERENCES delegation_child_allocations(id) ON DELETE CASCADE,
    CHECK(
      (state='planned' AND ready_at IS NULL AND bound_at IS NULL AND cleanup_started_at IS NULL AND removed_at IS NULL AND child_session_id IS NULL) OR
      (state='ready' AND ready_at IS NOT NULL AND bound_at IS NULL AND cleanup_started_at IS NULL AND removed_at IS NULL AND child_session_id IS NULL) OR
      (state='bound' AND ready_at IS NOT NULL AND bound_at IS NOT NULL AND cleanup_started_at IS NULL AND removed_at IS NULL AND child_session_id IS NOT NULL) OR
      (state='cleanup_planned' AND ready_at IS NOT NULL AND cleanup_started_at IS NOT NULL AND removed_at IS NULL) OR
      (state='unknown' AND removed_at IS NULL) OR
      (state='removed' AND ready_at IS NOT NULL AND cleanup_started_at IS NOT NULL AND removed_at IS NOT NULL)
    )
);

CREATE INDEX subagent_execution_bindings_parent
    ON subagent_execution_bindings(parent_session_id,parent_branch_id,created_at);

CREATE INDEX subagent_execution_bindings_state
    ON subagent_execution_bindings(state,created_at);

CREATE TRIGGER subagent_execution_route_bound
BEFORE INSERT ON subagent_execution_bindings
WHEN EXISTS(
  SELECT 1
  FROM delegation_child_allocations a
  JOIN delegation_roots r ON r.id=a.root_id
  WHERE a.id=NEW.delegation_allocation_id
    AND r.child_routing_revision_id IS NOT NULL
    AND a.selected_identity_json IS NULL
)
BEGIN
  SELECT RAISE(ABORT,'routed child identity must be selected before worktree planning');
END;

CREATE TABLE delegation_roots (
    id TEXT PRIMARY KEY,
    root_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    root_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    root_turn_id INTEGER NOT NULL CHECK(root_turn_id>=1),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    state TEXT NOT NULL CHECK(state IN ('active','exhausted','cancelled')),
    max_children_created INTEGER NOT NULL CHECK(max_children_created BETWEEN 1 AND 32),
    max_active_children INTEGER NOT NULL CHECK(max_active_children BETWEEN 1 AND 4),
    max_model_attempts INTEGER NOT NULL CHECK(max_model_attempts BETWEEN 1 AND 256),
    recursive_max_depth INTEGER NOT NULL CHECK(recursive_max_depth BETWEEN 1 AND 4),
    deadline_seconds INTEGER NOT NULL CHECK(deadline_seconds BETWEEN 1 AND 86400),
    deadline_at INTEGER NOT NULL,
    children_created INTEGER NOT NULL DEFAULT 0 CHECK(children_created>=0 AND children_created<=max_children_created),
    active_children INTEGER NOT NULL DEFAULT 0 CHECK(active_children>=0 AND active_children<=max_active_children),
    model_attempts_started INTEGER NOT NULL DEFAULT 0 CHECK(model_attempts_started>=0 AND model_attempts_started<=max_model_attempts),
    model_attempts_finished INTEGER NOT NULL DEFAULT 0 CHECK(model_attempts_finished>=0 AND model_attempts_finished<=model_attempts_started),
    input_tokens_known INTEGER NOT NULL DEFAULT 0 CHECK(input_tokens_known>=0),
    output_tokens_known INTEGER NOT NULL DEFAULT 0 CHECK(output_tokens_known>=0),
    calls_without_complete_usage INTEGER NOT NULL DEFAULT 0 CHECK(calls_without_complete_usage>=0 AND calls_without_complete_usage<=model_attempts_finished),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    cancelled_at INTEGER,
    child_routing_revision_id TEXT REFERENCES routing_strategy_revisions(revision_id) ON DELETE RESTRICT,
    planner_routing_revision_id TEXT REFERENCES routing_strategy_revisions(revision_id) ON DELETE RESTRICT,
    guardian_routing_revision_id TEXT REFERENCES routing_strategy_revisions(revision_id) ON DELETE RESTRICT,
    UNIQUE(root_session_id,root_branch_id,root_turn_id),
    CHECK(max_active_children<=max_children_created)
);

CREATE INDEX delegation_roots_state ON delegation_roots(state,deadline_at);

CREATE INDEX delegation_roots_child_route
    ON delegation_roots(child_routing_revision_id)
    WHERE child_routing_revision_id IS NOT NULL;

CREATE INDEX delegation_roots_planner_route
    ON delegation_roots(planner_routing_revision_id)
    WHERE planner_routing_revision_id IS NOT NULL;

CREATE INDEX delegation_roots_guardian_route
    ON delegation_roots(guardian_routing_revision_id)
    WHERE guardian_routing_revision_id IS NOT NULL;

CREATE TRIGGER delegation_root_recursive_depth_immutable
BEFORE UPDATE OF recursive_max_depth ON delegation_roots
BEGIN
  SELECT RAISE(ABORT,'delegation recursive max depth is immutable');
END;

CREATE TRIGGER delegation_root_child_route_immutable
BEFORE UPDATE OF child_routing_revision_id ON delegation_roots
BEGIN
  SELECT RAISE(ABORT,'delegation child routing revision is immutable');
END;

CREATE TRIGGER delegation_root_planner_route_pin_once
BEFORE UPDATE OF planner_routing_revision_id ON delegation_roots
WHEN OLD.planner_routing_revision_id IS NOT NEW.planner_routing_revision_id
     AND OLD.planner_routing_revision_id IS NOT NULL
BEGIN
  SELECT RAISE(ABORT,'delegation planner routing revision is immutable once pinned');
END;

CREATE TRIGGER delegation_root_guardian_route_pin_once
BEFORE UPDATE OF guardian_routing_revision_id ON delegation_roots
WHEN OLD.guardian_routing_revision_id IS NOT NEW.guardian_routing_revision_id
     AND OLD.guardian_routing_revision_id IS NOT NULL
BEGIN
  SELECT RAISE(ABORT,'delegation guardian routing revision is immutable once pinned');
END;

CREATE TABLE delegation_child_allocations (
    id TEXT PRIMARY KEY,
    root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    recursive_depth INTEGER NOT NULL CHECK(recursive_depth BETWEEN 1 AND 4),
    parent_allocation_id TEXT REFERENCES delegation_child_allocations(id) ON DELETE SET NULL,
    state TEXT NOT NULL CHECK(state IN ('reserved','bound','running','completed','failed','cancelled','interrupted')),
    child_session_id TEXT UNIQUE REFERENCES sessions(id) ON DELETE SET NULL,
    execution_binding_id TEXT UNIQUE REFERENCES subagent_execution_bindings(id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    bound_at INTEGER,
    running_at INTEGER,
    settled_at INTEGER,
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    routing_operation_id TEXT REFERENCES routing_operations(id) ON DELETE SET NULL,
    routing_target_id TEXT,
    routing_selection_source TEXT
    CHECK(routing_selection_source IS NULL OR routing_selection_source IN ('inherit','fixed','affinity','classifier')),
    selected_identity_json TEXT
    CHECK(selected_identity_json IS NULL OR (json_valid(selected_identity_json) AND length(selected_identity_json)<=16384)),
    routing_bound_at INTEGER,
    CHECK(
      (state='reserved' AND child_session_id IS NULL AND bound_at IS NULL AND running_at IS NULL AND settled_at IS NULL) OR
      (state='bound' AND child_session_id IS NOT NULL AND bound_at IS NOT NULL AND running_at IS NULL AND settled_at IS NULL) OR
      (state='running' AND child_session_id IS NOT NULL AND bound_at IS NOT NULL AND running_at IS NOT NULL AND settled_at IS NULL) OR
      (state IN ('completed','cancelled','interrupted') AND child_session_id IS NOT NULL AND bound_at IS NOT NULL AND settled_at IS NOT NULL) OR
      (state='failed' AND settled_at IS NOT NULL)
    )
);

CREATE INDEX delegation_child_allocations_root ON delegation_child_allocations(root_id,created_at);

CREATE INDEX delegation_child_allocations_state ON delegation_child_allocations(state,created_at);

CREATE INDEX delegation_child_allocations_parent
    ON delegation_child_allocations(parent_allocation_id,created_at);

CREATE UNIQUE INDEX delegation_child_allocations_route_operation
    ON delegation_child_allocations(routing_operation_id)
    WHERE routing_operation_id IS NOT NULL;

CREATE TRIGGER delegation_child_recursive_lineage_insert
BEFORE INSERT ON delegation_child_allocations
BEGIN
  SELECT CASE
    WHEN NEW.recursive_depth=1 AND NEW.parent_allocation_id IS NOT NULL
      THEN RAISE(ABORT,'root child cannot have parent allocation')
    WHEN NEW.recursive_depth>1 AND NEW.parent_allocation_id IS NULL
      THEN RAISE(ABORT,'recursive child requires parent allocation')
  END;
  SELECT CASE WHEN NOT EXISTS(
    SELECT 1 FROM delegation_roots r
    WHERE r.id=NEW.root_id AND NEW.recursive_depth<=r.recursive_max_depth
  ) THEN RAISE(ABORT,'recursive child exceeds root max depth') END;
  SELECT CASE WHEN NEW.parent_allocation_id IS NOT NULL AND NOT EXISTS(
    SELECT 1 FROM delegation_child_allocations p
    WHERE p.id=NEW.parent_allocation_id
      AND p.root_id=NEW.root_id
      AND p.recursive_depth+1=NEW.recursive_depth
      AND p.state='running'
  ) THEN RAISE(ABORT,'recursive child parent allocation mismatch') END;
END;

CREATE TABLE delegation_model_attempts (
    root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    child_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    turn_id INTEGER NOT NULL CHECK(turn_id>=1),
    ordinal INTEGER NOT NULL CHECK(ordinal>=1),
    invocation_identity_json TEXT NOT NULL CHECK(json_valid(invocation_identity_json) AND length(invocation_identity_json)<=16384),
    state TEXT NOT NULL CHECK(state IN ('started','finished','unknown')),
    outcome TEXT,
    input_tokens INTEGER CHECK(input_tokens IS NULL OR input_tokens>=0),
    output_tokens INTEGER CHECK(output_tokens IS NULL OR output_tokens>=0),
    usage_complete INTEGER NOT NULL DEFAULT 0 CHECK(usage_complete IN (0,1)),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    PRIMARY KEY(root_id,child_session_id,turn_id,ordinal)
);

CREATE INDEX delegation_model_attempts_state ON delegation_model_attempts(state,started_at);

CREATE TABLE delegation_routing_attempts (
    root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    allocation_id TEXT NOT NULL UNIQUE REFERENCES delegation_child_allocations(id) ON DELETE CASCADE,
    routing_operation_id TEXT NOT NULL UNIQUE REFERENCES routing_operations(id) ON DELETE CASCADE,
    classifier_identity_json TEXT NOT NULL CHECK(json_valid(classifier_identity_json) AND length(classifier_identity_json)<=16384),
    state TEXT NOT NULL CHECK(state IN ('started','finished','unknown')),
    outcome TEXT,
    metadata_json TEXT CHECK(metadata_json IS NULL OR (json_valid(metadata_json) AND length(metadata_json)<=16384)),
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    PRIMARY KEY(root_id,allocation_id,routing_operation_id)
);

CREATE INDEX delegation_routing_attempts_state
    ON delegation_routing_attempts(state,started_at);

CREATE TABLE team_templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id),
    status TEXT NOT NULL CHECK(status IN ('active','disabled')),
    created_at INTEGER NOT NULL,
    UNIQUE(owner_user_id,name)
);

CREATE TABLE team_template_revisions (
    revision_id TEXT PRIMARY KEY,
    team_id TEXT NOT NULL REFERENCES team_templates(id) ON DELETE CASCADE,
    revision_no INTEGER NOT NULL CHECK(revision_no>=1),
    definition_sha256 TEXT NOT NULL CHECK(length(definition_sha256)=64),
    definition_json TEXT NOT NULL CHECK(json_valid(definition_json) AND length(definition_json)<=65536),
    created_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    UNIQUE(team_id,revision_no)
);

CREATE TRIGGER team_template_revisions_immutable_update
BEFORE UPDATE ON team_template_revisions
BEGIN SELECT RAISE(ABORT,'team template revisions are immutable'); END;

CREATE TRIGGER team_template_revisions_immutable_delete
BEFORE DELETE ON team_template_revisions
BEGIN SELECT RAISE(ABORT,'team template revisions are immutable'); END;

CREATE TABLE team_runs (
    id TEXT PRIMARY KEY,
    revision_id TEXT NOT NULL REFERENCES team_template_revisions(revision_id) ON DELETE RESTRICT,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    state TEXT NOT NULL CHECK(state IN ('admitted','running','joined','failed','interrupted')),
    task_sha256 TEXT NOT NULL CHECK(length(task_sha256)=64),
    publisher_kind TEXT NOT NULL CHECK(publisher_kind='parent_agent'),
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    settled_at INTEGER,
    failure_code TEXT CHECK(failure_code IS NULL OR length(failure_code)<=64),
    CHECK(
      (state='admitted' AND started_at IS NULL AND settled_at IS NULL) OR
      (state='running' AND started_at IS NOT NULL AND settled_at IS NULL) OR
      (state IN ('joined','failed','interrupted') AND started_at IS NOT NULL AND settled_at IS NOT NULL)
    )
);

CREATE INDEX team_runs_parent ON team_runs(parent_session_id,parent_branch_id,parent_turn_id,created_at);

CREATE INDEX team_runs_state ON team_runs(state,created_at);

CREATE TABLE team_run_members (
    team_run_id TEXT NOT NULL REFERENCES team_runs(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    role TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('pending','running','completed','failed','interrupted')),
    subagent_id TEXT UNIQUE,
    child_session_id TEXT UNIQUE REFERENCES sessions(id) ON DELETE SET NULL,
    answer_sha256 TEXT CHECK(answer_sha256 IS NULL OR length(answer_sha256)=64),
    answer_truncated INTEGER NOT NULL DEFAULT 0 CHECK(answer_truncated IN (0,1)),
    started_at INTEGER,
    settled_at INTEGER,
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    PRIMARY KEY(team_run_id,member_id),
    UNIQUE(team_run_id,ordinal),
    CHECK(
      (state='pending' AND started_at IS NULL AND settled_at IS NULL AND child_session_id IS NULL) OR
      (state='running' AND started_at IS NOT NULL AND settled_at IS NULL) OR
      (state IN ('completed','failed','interrupted') AND started_at IS NOT NULL AND settled_at IS NOT NULL)
    )
);

CREATE INDEX team_run_members_state ON team_run_members(state,started_at);

CREATE TABLE team_join_receipts (
    team_run_id TEXT PRIMARY KEY REFERENCES team_runs(id) ON DELETE CASCADE,
    policy TEXT NOT NULL CHECK(policy='all_required'),
    manifest_json TEXT NOT NULL CHECK(json_valid(manifest_json) AND length(manifest_json)<=65536),
    joined_sha256 TEXT NOT NULL CHECK(length(joined_sha256)=64),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER team_join_receipts_immutable_update
BEFORE UPDATE ON team_join_receipts
BEGIN SELECT RAISE(ABORT,'team join receipts are immutable'); END;

CREATE TRIGGER team_join_receipts_immutable_delete
BEFORE DELETE ON team_join_receipts
BEGIN SELECT RAISE(ABORT,'team join receipts are immutable'); END;

CREATE TABLE planner_operations (
    id TEXT PRIMARY KEY,
    root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    parent_branch_head TEXT NOT NULL,
    parent_branch_revision INTEGER NOT NULL CHECK(parent_branch_revision>=0),
    strategy_revision_id TEXT NOT NULL REFERENCES routing_strategy_revisions(revision_id) ON DELETE RESTRICT,
    planner_identity_json TEXT NOT NULL CHECK(json_valid(planner_identity_json) AND length(planner_identity_json)<=16384),
    input_sha256 TEXT NOT NULL CHECK(length(input_sha256)=64),
    evidence_json TEXT NOT NULL CHECK(json_valid(evidence_json) AND length(evidence_json)<=262144),
    state TEXT NOT NULL CHECK(state IN ('admitted','started','planned','running','joined','failed','cancelled','unknown','interrupted')),
    proposal_sha256 TEXT CHECK(proposal_sha256 IS NULL OR length(proposal_sha256)=64),
    proposal_json TEXT CHECK(proposal_json IS NULL OR (json_valid(proposal_json) AND length(proposal_json)<=65536)),
    metadata_json TEXT CHECK(metadata_json IS NULL OR (json_valid(metadata_json) AND length(metadata_json)<=16384)),
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    planned_at INTEGER,
    settled_at INTEGER,
    CHECK(
      (state='admitted' AND started_at IS NULL AND planned_at IS NULL AND settled_at IS NULL AND proposal_json IS NULL) OR
      (state='started' AND started_at IS NOT NULL AND planned_at IS NULL AND settled_at IS NULL AND proposal_json IS NULL) OR
      (state IN ('planned','running') AND started_at IS NOT NULL AND planned_at IS NOT NULL AND settled_at IS NULL AND proposal_json IS NOT NULL) OR
      (state='joined' AND started_at IS NOT NULL AND planned_at IS NOT NULL AND settled_at IS NOT NULL AND proposal_json IS NOT NULL) OR
      (state IN ('failed','cancelled','unknown','interrupted') AND settled_at IS NOT NULL)
    )
);

CREATE INDEX planner_operations_parent
    ON planner_operations(parent_session_id,parent_branch_id,parent_turn_id,created_at);

CREATE INDEX planner_operations_state ON planner_operations(state,created_at);

CREATE TABLE planner_task_runs (
    planner_operation_id TEXT NOT NULL REFERENCES planner_operations(id) ON DELETE CASCADE,
    task_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    role TEXT NOT NULL,
    dependencies_json TEXT NOT NULL CHECK(json_valid(dependencies_json) AND length(dependencies_json)<=4096),
    state TEXT NOT NULL CHECK(state IN ('pending','running','completed','failed','interrupted')),
    subagent_id TEXT UNIQUE,
    child_session_id TEXT UNIQUE REFERENCES sessions(id) ON DELETE SET NULL,
    answer_sha256 TEXT CHECK(answer_sha256 IS NULL OR length(answer_sha256)=64),
    answer_truncated INTEGER NOT NULL DEFAULT 0 CHECK(answer_truncated IN (0,1)),
    started_at INTEGER,
    settled_at INTEGER,
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    PRIMARY KEY(planner_operation_id,task_id),
    UNIQUE(planner_operation_id,ordinal),
    CHECK(
      (state='pending' AND started_at IS NULL AND settled_at IS NULL AND child_session_id IS NULL) OR
      (state='running' AND started_at IS NOT NULL AND settled_at IS NULL) OR
      (state IN ('completed','failed','interrupted') AND started_at IS NOT NULL AND settled_at IS NOT NULL)
    )
);

CREATE INDEX planner_task_runs_state ON planner_task_runs(state,started_at);

CREATE TABLE planner_join_receipts (
    planner_operation_id TEXT PRIMARY KEY REFERENCES planner_operations(id) ON DELETE CASCADE,
    manifest_json TEXT NOT NULL CHECK(json_valid(manifest_json) AND length(manifest_json)<=65536),
    joined_sha256 TEXT NOT NULL CHECK(length(joined_sha256)=64),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER planner_join_receipts_immutable_update
BEFORE UPDATE ON planner_join_receipts
BEGIN SELECT RAISE(ABORT,'planner join receipts are immutable'); END;

CREATE TRIGGER planner_join_receipts_immutable_delete
BEFORE DELETE ON planner_join_receipts
BEGIN SELECT RAISE(ABORT,'planner join receipts are immutable'); END;

CREATE TABLE review_operations (
    id TEXT PRIMARY KEY,
    root_id TEXT NOT NULL REFERENCES delegation_roots(id) ON DELETE CASCADE,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id),
    parent_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    parent_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    parent_turn_id INTEGER NOT NULL CHECK(parent_turn_id>=1),
    source_kind TEXT NOT NULL CHECK(source_kind IN ('team','planner')),
    source_id TEXT NOT NULL,
    source_sha256 TEXT NOT NULL CHECK(length(source_sha256)=64),
    strategy_revision_id TEXT NOT NULL REFERENCES routing_strategy_revisions(revision_id) ON DELETE RESTRICT,
    parent_identity_json TEXT NOT NULL CHECK(json_valid(parent_identity_json) AND length(parent_identity_json)<=16384),
    guardian_identity_json TEXT NOT NULL CHECK(json_valid(guardian_identity_json) AND length(guardian_identity_json)<=16384),
    input_sha256 TEXT NOT NULL CHECK(length(input_sha256)=64),
    policy_sha256 TEXT NOT NULL CHECK(length(policy_sha256)=64),
    policy_text TEXT NOT NULL CHECK(length(policy_text)>=1 AND length(policy_text)<=8192),
    objective_sha256 TEXT NOT NULL CHECK(length(objective_sha256)=64),
    state TEXT NOT NULL CHECK(state IN (
      'admitted','started','pass','deny','waiting_human','needs_evidence',
      'failed','cancelled','unknown','interrupted'
    )),
    verdict_sha256 TEXT CHECK(verdict_sha256 IS NULL OR length(verdict_sha256)=64),
    verdict_json TEXT CHECK(verdict_json IS NULL OR (json_valid(verdict_json) AND length(verdict_json)<=8192)),
    metadata_json TEXT CHECK(metadata_json IS NULL OR (json_valid(metadata_json) AND length(metadata_json)<=16384)),
    error TEXT CHECK(error IS NULL OR length(error)<=4096),
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    settled_at INTEGER,
    UNIQUE(source_kind,source_id),
    CHECK(
      (state='admitted' AND started_at IS NULL AND settled_at IS NULL AND verdict_json IS NULL) OR
      (state='started' AND started_at IS NOT NULL AND settled_at IS NULL AND verdict_json IS NULL) OR
      (state IN ('pass','deny','waiting_human','needs_evidence')
        AND started_at IS NOT NULL AND settled_at IS NOT NULL AND verdict_json IS NOT NULL) OR
      (state IN ('failed','cancelled','unknown','interrupted') AND settled_at IS NOT NULL)
    )
);

CREATE INDEX review_operations_parent
    ON review_operations(parent_session_id,parent_branch_id,parent_turn_id,created_at);

CREATE INDEX review_operations_state ON review_operations(state,created_at);

CREATE TRIGGER review_operations_authority_immutable
BEFORE UPDATE OF root_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
                 source_kind,source_id,source_sha256,strategy_revision_id,parent_identity_json,
                 guardian_identity_json,input_sha256,policy_sha256,policy_text,objective_sha256,created_at
ON review_operations
BEGIN SELECT RAISE(ABORT,'review operation authority snapshot is immutable'); END;

CREATE TABLE review_human_approvals (
    review_operation_id TEXT PRIMARY KEY REFERENCES review_operations(id) ON DELETE CASCADE,
    state TEXT NOT NULL CHECK(state IN ('waiting','approved','denied')),
    requested_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    decided_by_user_id TEXT REFERENCES users(user_id),
    created_at INTEGER NOT NULL,
    decided_at INTEGER,
    CHECK(
      (state='waiting' AND decided_by_user_id IS NULL AND decided_at IS NULL) OR
      (state IN ('approved','denied') AND decided_by_user_id IS NOT NULL AND decided_at IS NOT NULL)
    )
);

CREATE INDEX review_human_approvals_state ON review_human_approvals(state,created_at);

CREATE TRIGGER review_human_approval_terminal_update
BEFORE UPDATE OF state ON review_human_approvals
WHEN OLD.state <> 'waiting'
BEGIN SELECT RAISE(ABORT,'review human approval is already terminal'); END;

CREATE TRIGGER review_human_approvals_immutable_delete
BEFORE DELETE ON review_human_approvals
BEGIN SELECT RAISE(ABORT,'review human approvals are immutable'); END;

CREATE TABLE review_release_receipts (
    review_operation_id TEXT PRIMARY KEY REFERENCES review_operations(id) ON DELETE CASCADE,
    source_sha256 TEXT NOT NULL CHECK(length(source_sha256)=64),
    basis TEXT NOT NULL CHECK(basis IN ('guardian_pass','human_approved')),
    released_by_user_id TEXT NOT NULL REFERENCES users(user_id),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER review_release_receipts_immutable_update
BEFORE UPDATE ON review_release_receipts
BEGIN SELECT RAISE(ABORT,'review release receipts are immutable'); END;

CREATE TRIGGER review_release_receipts_immutable_delete
BEFORE DELETE ON review_release_receipts
BEGIN SELECT RAISE(ABORT,'review release receipts are immutable'); END;

-- Schedules and participation

CREATE TABLE pipeline_schedules (
    id TEXT PRIMARY KEY,
    actor_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK(length(name)>=1 AND length(name)<=128),
    pipeline_id TEXT NOT NULL REFERENCES pipelines(id) ON DELETE RESTRICT,
    revision_id TEXT NOT NULL REFERENCES pipeline_revisions(revision_id) ON DELETE RESTRICT,
    binding_id TEXT NOT NULL REFERENCES pipeline_bindings(id) ON DELETE RESTRICT,
    input_utf8 BLOB NOT NULL CHECK(length(input_utf8)<=262144),
    interval_seconds INTEGER NOT NULL CHECK(interval_seconds BETWEEN 60 AND 2592000),
    overlap_policy TEXT NOT NULL CHECK(overlap_policy IN ('skip','serial')),
    state TEXT NOT NULL CHECK(state IN ('active','paused')),
    generation INTEGER NOT NULL CHECK(generation>=1),
    next_due_at INTEGER NOT NULL,
    next_occurrence_no INTEGER NOT NULL CHECK(next_occurrence_no>=1),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(actor_user_id,name)
);

CREATE INDEX pipeline_schedules_due
    ON pipeline_schedules(state,next_due_at,id);

CREATE TRIGGER pipeline_schedule_binding_matches_authority
BEFORE INSERT ON pipeline_schedules
WHEN NOT EXISTS (
    SELECT 1 FROM pipeline_bindings b
    WHERE b.id=NEW.binding_id
      AND b.pipeline_id=NEW.pipeline_id
      AND b.revision_id=NEW.revision_id
      AND b.scope_kind='user'
      AND b.scope_user_id=NEW.actor_user_id
      AND b.mode='task'
      AND b.status='active'
)
BEGIN SELECT RAISE(ABORT,'schedule requires exact active user task binding'); END;

CREATE TRIGGER pipeline_schedule_authority_immutable
BEFORE UPDATE OF name,actor_user_id,pipeline_id,revision_id,binding_id,input_utf8,
                 interval_seconds,overlap_policy,created_at
ON pipeline_schedules
BEGIN SELECT RAISE(ABORT,'schedule authority snapshot is immutable'); END;

CREATE TABLE pipeline_schedule_occurrences (
    id TEXT PRIMARY KEY,
    schedule_id TEXT NOT NULL REFERENCES pipeline_schedules(id) ON DELETE CASCADE,
    occurrence_no INTEGER NOT NULL CHECK(occurrence_no>=1),
    due_at INTEGER NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('claimed','admitted','completed','failed','skipped','blocked')),
    claim_generation INTEGER NOT NULL CHECK(claim_generation>=1),
    claimed_by TEXT NOT NULL CHECK(length(claimed_by)>=1 AND length(claimed_by)<=128),
    request_id TEXT NOT NULL CHECK(length(request_id)>=1 AND length(request_id)<=128),
    pipeline_run_id TEXT REFERENCES pipeline_runs(id) ON DELETE RESTRICT,
    reason TEXT CHECK(reason IS NULL OR length(reason)<=1024),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(schedule_id,occurrence_no),
    UNIQUE(request_id)
);

CREATE INDEX pipeline_schedule_occurrences_run
    ON pipeline_schedule_occurrences(pipeline_run_id)
    WHERE pipeline_run_id IS NOT NULL;

CREATE TRIGGER pipeline_schedule_occurrence_identity_immutable
BEFORE UPDATE OF schedule_id,occurrence_no,due_at,claim_generation,claimed_by,request_id,created_at
ON pipeline_schedule_occurrences
BEGIN SELECT RAISE(ABORT,'schedule occurrence identity is immutable'); END;

CREATE TABLE session_participation_state (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    audience_epoch INTEGER NOT NULL CHECK(audience_epoch>=1),
    management_revision INTEGER NOT NULL CHECK(management_revision>=1),
    updated_at INTEGER NOT NULL
);

CREATE TABLE session_participation_grants (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    can_view INTEGER NOT NULL CHECK(can_view IN (0,1)),
    can_contribute INTEGER NOT NULL CHECK(can_contribute IN (0,1)),
    can_submit INTEGER NOT NULL CHECK(can_submit IN (0,1)),
    can_control INTEGER NOT NULL CHECK(can_control IN (0,1)),
    can_manage INTEGER NOT NULL CHECK(can_manage IN (0,1)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    revision INTEGER NOT NULL CHECK(revision>=1),
    granted_by_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,user_id),
    CHECK(
        (status='active' AND can_view=1)
        OR
        (status='revoked' AND can_view=0 AND can_contribute=0
         AND can_submit=0 AND can_control=0 AND can_manage=0)
    ),
    CHECK(can_view=1 OR (can_contribute=0 AND can_submit=0 AND can_control=0 AND can_manage=0))
);

CREATE INDEX session_participation_active
    ON session_participation_grants(session_id,user_id,revision)
    WHERE status='active';

CREATE TABLE remote_view_grants (
    grant_id TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domains(domain_id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(workspace_id) ON DELETE CASCADE,
    workspace_revision INTEGER NOT NULL CHECK(workspace_revision>=1),
    workspace_policy_revision INTEGER NOT NULL CHECK(workspace_policy_revision>=1),

    target_machine_id TEXT NOT NULL REFERENCES machines(machine_id) ON DELETE RESTRICT,
    target_machine_node_id TEXT NOT NULL,
    target_machine_security_epoch INTEGER NOT NULL CHECK(target_machine_security_epoch>=1),
    target_machine_capability_revision INTEGER NOT NULL CHECK(target_machine_capability_revision>=1),

    requester_machine_id TEXT NOT NULL REFERENCES machines(machine_id) ON DELETE RESTRICT,
    requester_machine_node_id TEXT NOT NULL,
    requester_machine_security_epoch INTEGER NOT NULL CHECK(requester_machine_security_epoch>=1),
    requester_machine_capability_revision INTEGER NOT NULL CHECK(requester_machine_capability_revision>=1),

    peer_id TEXT NOT NULL REFERENCES awnet_peers(peer_id) ON DELETE RESTRICT,
    peer_node_id TEXT NOT NULL,
    peer_security_epoch INTEGER NOT NULL CHECK(peer_security_epoch>=1),
    peer_public_key TEXT NOT NULL,

    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    stable_principal TEXT NOT NULL,
    user_security_epoch INTEGER NOT NULL CHECK(user_security_epoch>=1),
    domain_policy_revision INTEGER NOT NULL CHECK(domain_policy_revision>=1),
    domain_security_epoch INTEGER NOT NULL CHECK(domain_security_epoch>=1),

    device_binding_id TEXT NOT NULL REFERENCES portable_identity_bindings(binding_id) ON DELETE RESTRICT,
    device_id TEXT NOT NULL,
    device_public_key TEXT NOT NULL,

    permissions_json TEXT NOT NULL CHECK(json_valid(permissions_json)),
    status TEXT NOT NULL CHECK(status IN ('active','revoked')),
    revision INTEGER NOT NULL CHECK(revision>=1),
    issued_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revoked_at INTEGER,
    CHECK(expires_at>issued_at),
    CHECK((status='active' AND revoked_at IS NULL) OR status='revoked')
);

CREATE INDEX remote_view_grants_active_user
    ON remote_view_grants(user_id,workspace_id,status,expires_at);

CREATE INDEX remote_view_grants_active_peer
    ON remote_view_grants(peer_node_id,requester_machine_id,status,expires_at);

-- Admission, Agents and exposure

CREATE TABLE policy_admission_current (
    admission_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL,
    turn_id INTEGER NOT NULL CHECK(turn_id>=1),
    call_id TEXT NOT NULL,
    canonical_target TEXT NOT NULL,
    subject_actor TEXT NOT NULL,
    request_sha256 TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision>=1),
    fact_json TEXT NOT NULL CHECK(json_valid(fact_json)),
    updated_at INTEGER NOT NULL
);

CREATE INDEX policy_admission_current_turn
    ON policy_admission_current(session_id,branch_id,turn_id,admission_id);

CREATE INDEX policy_admission_current_replay
    ON policy_admission_current(session_id,branch_id,turn_id,call_id,canonical_target);

CREATE TABLE remote_start_current (
    attempt_key BLOB PRIMARY KEY CHECK(length(attempt_key)=32),
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    actor TEXT NOT NULL,
    original_invocation_id TEXT NOT NULL,
    effect_attempt_id TEXT NOT NULL,
    turn_id INTEGER NOT NULL CHECK(turn_id>=1),
    authorization_json TEXT NOT NULL CHECK(json_valid(authorization_json)),
    created_at INTEGER NOT NULL,
    UNIQUE(session_id,actor,original_invocation_id,effect_attempt_id)
);

CREATE INDEX remote_start_current_turn
    ON remote_start_current(session_id,actor,turn_id,effect_attempt_id);

CREATE TABLE agent_job_wake_admissions (
    recipient_ref TEXT NOT NULL,
    actor TEXT NOT NULL,
    authority_ref TEXT NOT NULL UNIQUE,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    membership_epoch INTEGER NOT NULL CHECK(membership_epoch>=1),
    audience_epoch INTEGER NOT NULL CHECK(audience_epoch>=1),
    is_owner INTEGER NOT NULL CHECK(is_owner IN (0,1)),
    tool_name TEXT NOT NULL,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('host','mcp','extension')),
    source_id TEXT NOT NULL,
    source_epoch INTEGER NOT NULL CHECK(source_epoch>=1),
    execution_site TEXT NOT NULL,
    is_visible INTEGER NOT NULL CHECK(is_visible IN (0,1)),
    registry_revision INTEGER CHECK(registry_revision IS NULL OR registry_revision>=1),
    authority_revision INTEGER NOT NULL CHECK(authority_revision>=1),
    effect TEXT NOT NULL CHECK(effect IN ('read','write','process','control','unknown')),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(recipient_ref,actor),
    CHECK((is_visible=1 AND registry_revision IS NOT NULL)
       OR (is_visible=0 AND registry_revision IS NULL))
);

CREATE INDEX agent_job_wake_admissions_session
    ON agent_job_wake_admissions(session_id,recipient_ref);

CREATE TABLE job_exposure_current (
    kind TEXT NOT NULL CHECK(kind IN ('agent','finite')),
    generation TEXT NOT NULL,
    canonical_ref TEXT NOT NULL,
    domain_handle TEXT NOT NULL,
    identity_handle TEXT NOT NULL,
    project_handle TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK(position>=1),
    state TEXT NOT NULL CHECK(state IN ('published','reserved','released')),
    writer_epoch INTEGER CHECK(writer_epoch IS NULL OR writer_epoch>=1),
    PRIMARY KEY(kind,generation,canonical_ref),
    CHECK((kind='agent' AND generation='' AND state='published' AND writer_epoch IS NULL)
       OR (kind='finite' AND generation<>'' AND writer_epoch IS NOT NULL))
);

CREATE UNIQUE INDEX job_exposure_current_position
    ON job_exposure_current(position);

CREATE INDEX job_exposure_agent_page
    ON job_exposure_current(
        domain_handle,identity_handle,project_handle,position DESC,canonical_ref
    ) WHERE kind='agent' AND state='published';

CREATE INDEX job_exposure_finite_page
    ON job_exposure_current(
        domain_handle,identity_handle,project_handle,generation,state,position DESC,canonical_ref
    ) WHERE kind='finite';

CREATE TABLE agent_state_current (
    domain_handle TEXT NOT NULL,
    identity_handle TEXT NOT NULL,
    project_handle TEXT NOT NULL,
    agent_handle TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE RESTRICT,
    branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE RESTRICT,
    owner_kind TEXT NOT NULL CHECK(owner_kind IN ('user','group')),
    owner_handle TEXT NOT NULL,
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 160),
    rev INTEGER NOT NULL CHECK(rev>=1),
    acl_rev INTEGER NOT NULL CHECK(acl_rev>=1),
    lifecycle TEXT NOT NULL CHECK(lifecycle IN ('open','closing','closed')),
    admission TEXT NOT NULL CHECK(admission IN ('open','held')),
    history_base_id TEXT,
    history_grant_id TEXT,
    parent_agent_ref TEXT,
    sandbox_id TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    desired_harness_revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    harness_binding_rev INTEGER NOT NULL DEFAULT 0
    CHECK((desired_harness_revision IS NULL AND harness_binding_rev=0)
       OR (desired_harness_revision IS NOT NULL AND harness_binding_rev>0)),
    PRIMARY KEY(domain_handle,identity_handle,project_handle,agent_handle),
    UNIQUE(session_id,branch_id),
    CHECK((lifecycle='open') OR admission='held')
);

CREATE INDEX agent_state_by_project
    ON agent_state_current(domain_handle,identity_handle,project_handle,created_at,agent_handle);

CREATE INDEX agent_state_by_owner
    ON agent_state_current(owner_kind,owner_handle,domain_handle,project_handle,agent_handle);

CREATE TABLE agent_acl_current (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    principal_kind TEXT NOT NULL CHECK(principal_kind IN ('user','group')),
    principal_handle TEXT NOT NULL,
    can_view INTEGER NOT NULL CHECK(can_view IN (0,1)),
    can_contribute INTEGER NOT NULL CHECK(can_contribute IN (0,1)),
    can_submit INTEGER NOT NULL CHECK(can_submit IN (0,1)),
    can_control INTEGER NOT NULL CHECK(can_control IN (0,1)),
    can_derive INTEGER NOT NULL CHECK(can_derive IN (0,1)),
    can_share INTEGER NOT NULL CHECK(can_share IN (0,1)),
    can_manage INTEGER NOT NULL CHECK(can_manage IN (0,1)),
    grant_rev INTEGER NOT NULL CHECK(grant_rev>=1),
    granted_by_handle TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,branch_id,principal_kind,principal_handle),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE CASCADE,
    CHECK(can_view=1 OR (
        can_contribute=0 AND can_submit=0 AND can_control=0 AND
        can_derive=0 AND can_share=0 AND can_manage=0
    ))
);

CREATE INDEX agent_acl_by_principal
    ON agent_acl_current(principal_kind,principal_handle,session_id,branch_id);

-- Principals, disclosure and history

CREATE TABLE domain_principals (
    domain_id TEXT NOT NULL REFERENCES domains(domain_id) ON DELETE CASCADE,
    principal_handle TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('user','group')),
    user_id TEXT REFERENCES users(user_id) ON DELETE RESTRICT,
    status TEXT NOT NULL CHECK(status IN ('active','deleted')),
    display_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(display_json)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(domain_id,principal_handle),
    UNIQUE(domain_id,user_id),
    CHECK((kind='user' AND user_id IS NOT NULL) OR (kind='group' AND user_id IS NULL))
);

CREATE INDEX domain_principals_by_kind
    ON domain_principals(domain_id,status,kind,principal_handle);

CREATE TABLE principal_groups (
    domain_id TEXT NOT NULL,
    principal_handle TEXT NOT NULL,
    owner_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    rev INTEGER NOT NULL CHECK(rev>=1),
    deleted_at INTEGER,
    PRIMARY KEY(domain_id,principal_handle),
    FOREIGN KEY(domain_id,principal_handle)
        REFERENCES domain_principals(domain_id,principal_handle) ON DELETE RESTRICT
);

CREATE TABLE principal_group_members (
    domain_id TEXT NOT NULL,
    group_handle TEXT NOT NULL,
    member_handle TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('active','removed')),
    revision INTEGER NOT NULL CHECK(revision>=1),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(domain_id,group_handle,member_handle),
    FOREIGN KEY(domain_id,group_handle)
        REFERENCES principal_groups(domain_id,principal_handle) ON DELETE CASCADE,
    FOREIGN KEY(domain_id,member_handle)
        REFERENCES domain_principals(domain_id,principal_handle) ON DELETE RESTRICT,
    CHECK(group_handle<>member_handle)
);

CREATE INDEX principal_group_members_active
    ON principal_group_members(domain_id,member_handle,group_handle,revision)
    WHERE state='active';

CREATE TABLE disclosure_authority_roots (
    root_digest TEXT PRIMARY KEY CHECK(length(root_digest)=64),
    kind TEXT NOT NULL,
    stable_key TEXT NOT NULL,
    evidence_json TEXT NOT NULL CHECK(json_valid(evidence_json)),
    created_at INTEGER NOT NULL,
    UNIQUE(kind,stable_key,evidence_json)
);

CREATE TRIGGER disclosure_authority_roots_immutable_update
BEFORE UPDATE ON disclosure_authority_roots
BEGIN SELECT RAISE(ABORT,'disclosure authority roots are immutable'); END;

CREATE TABLE disclosure_manifest_nodes (
    node_digest TEXT PRIMARY KEY CHECK(length(node_digest)=64),
    node_kind TEXT NOT NULL CHECK(node_kind IN ('leaf','branch')),
    item_count INTEGER NOT NULL CHECK(item_count>=0),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER disclosure_manifest_nodes_immutable_update
BEFORE UPDATE ON disclosure_manifest_nodes
BEGIN SELECT RAISE(ABORT,'disclosure manifest nodes are immutable'); END;

CREATE TABLE disclosure_manifest_entries (
    node_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    entry_kind TEXT NOT NULL CHECK(entry_kind IN ('fact','authority_root')),
    entry_ref TEXT NOT NULL,
    PRIMARY KEY(node_digest,ordinal),
    UNIQUE(node_digest,entry_kind,entry_ref)
);

CREATE TRIGGER disclosure_manifest_entries_immutable_update
BEFORE UPDATE ON disclosure_manifest_entries
BEGIN SELECT RAISE(ABORT,'disclosure manifest entries are immutable'); END;

CREATE TABLE disclosure_manifest_children (
    node_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    child_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE RESTRICT,
    PRIMARY KEY(node_digest,ordinal),
    UNIQUE(node_digest,child_digest)
);

CREATE TRIGGER disclosure_manifest_children_immutable_update
BEFORE UPDATE ON disclosure_manifest_children
BEGIN SELECT RAISE(ABORT,'disclosure manifest children are immutable'); END;

CREATE TABLE history_spans (
    span_id TEXT PRIMARY KEY,
    seal_key TEXT NOT NULL UNIQUE CHECK(length(seal_key)=64),
    source_agent_ref TEXT NOT NULL,
    backing_session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE RESTRICT,
    backing_branch_id TEXT NOT NULL REFERENCES branches(id) ON DELETE RESTRICT,
    local_root_node TEXT NOT NULL,
    exact_head_node TEXT NOT NULL,
    content_digest TEXT NOT NULL CHECK(length(content_digest)=64),
    provenance_digest TEXT NOT NULL CHECK(length(provenance_digest)=64),
    manifest_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE RESTRICT,
    total_turns INTEGER NOT NULL CHECK(total_turns>=0),
    next_turn INTEGER NOT NULL CHECK(next_turn>=1),
    created_at INTEGER NOT NULL,
    FOREIGN KEY(backing_session_id,local_root_node) REFERENCES nodes(session_id,id) ON DELETE RESTRICT,
    FOREIGN KEY(backing_session_id,exact_head_node) REFERENCES nodes(session_id,id) ON DELETE RESTRICT
);

CREATE INDEX history_spans_backing
    ON history_spans(backing_session_id,backing_branch_id,exact_head_node);

CREATE TRIGGER history_spans_immutable_update
BEFORE UPDATE ON history_spans
BEGIN SELECT RAISE(ABORT,'history spans are immutable'); END;

CREATE TABLE history_span_nodes (
    span_id TEXT NOT NULL REFERENCES history_spans(span_id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    node_id TEXT NOT NULL,
    node_digest TEXT NOT NULL CHECK(length(node_digest)=64),
    PRIMARY KEY(span_id,ordinal),
    UNIQUE(span_id,node_id)
);

CREATE TRIGGER history_span_nodes_immutable_update
BEFORE UPDATE ON history_span_nodes
BEGIN SELECT RAISE(ABORT,'history span node links are immutable'); END;

CREATE TABLE history_bases (
    base_id TEXT PRIMARY KEY,
    seal_key TEXT NOT NULL UNIQUE CHECK(length(seal_key)=64),
    parent_base_id TEXT REFERENCES history_bases(base_id) ON DELETE RESTRICT,
    local_span_id TEXT NOT NULL REFERENCES history_spans(span_id) ON DELETE RESTRICT,
    total_turns INTEGER NOT NULL CHECK(total_turns>=0),
    next_turn INTEGER NOT NULL CHECK(next_turn>=1),
    history_content_digest TEXT NOT NULL CHECK(length(history_content_digest)=64),
    manifest_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL
);

CREATE INDEX history_bases_parent ON history_bases(parent_base_id,base_id);

CREATE TRIGGER history_bases_immutable_update
BEFORE UPDATE ON history_bases
BEGIN SELECT RAISE(ABORT,'history bases are immutable'); END;

CREATE TABLE history_grants (
    grant_id TEXT PRIMARY KEY,
    base_id TEXT NOT NULL REFERENCES history_bases(base_id) ON DELETE RESTRICT,
    source_agent_ref TEXT NOT NULL,
    destination_agent_ref TEXT NOT NULL,
    manifest_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE RESTRICT,
    created_by_handle TEXT NOT NULL,
    supersedes_grant_id TEXT REFERENCES history_grants(grant_id) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL
);

CREATE INDEX history_grants_destination ON history_grants(destination_agent_ref,created_at,grant_id);

CREATE TRIGGER history_grants_immutable_update
BEFORE UPDATE ON history_grants
BEGIN SELECT RAISE(ABORT,'history grants are immutable'); END;

CREATE TABLE history_grant_principals (
    grant_id TEXT NOT NULL REFERENCES history_grants(grant_id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    principal_kind TEXT NOT NULL CHECK(principal_kind IN ('user','group')),
    principal_handle TEXT NOT NULL,
    PRIMARY KEY(grant_id,ordinal),
    UNIQUE(grant_id,principal_kind,principal_handle)
);

CREATE TRIGGER history_grant_principals_immutable_update
BEFORE UPDATE ON history_grant_principals
BEGIN SELECT RAISE(ABORT,'history grant principals are immutable'); END;

-- Sandboxes and staged Agent inputs

CREATE TABLE sandboxes_current (
    sandbox_id TEXT PRIMARY KEY,
    domain_handle TEXT NOT NULL,
    identity_handle TEXT NOT NULL,
    project_handle TEXT NOT NULL,
    sandbox_handle TEXT NOT NULL,
    parent_sandbox_id TEXT REFERENCES sandboxes_current(sandbox_id) ON DELETE RESTRICT,
    working_directory TEXT NOT NULL,
    tool_root TEXT NOT NULL,
    layout_digest TEXT NOT NULL CHECK(length(layout_digest)=64),
    rev INTEGER NOT NULL CHECK(rev>=1),
    lifecycle TEXT NOT NULL CHECK(lifecycle IN ('open','closed')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(domain_handle,identity_handle,project_handle,sandbox_handle),
    FOREIGN KEY(domain_handle,identity_handle)
        REFERENCES domain_principals(domain_id,principal_handle) ON DELETE RESTRICT,
    FOREIGN KEY(project_handle)
        REFERENCES workspaces(workspace_id) ON DELETE RESTRICT,
    CHECK(length(sandbox_handle) BETWEEN 1 AND 64),
    CHECK(
        sandbox_id =
        '/d:' || domain_handle ||
        '/i:' || identity_handle ||
        '/p:' || project_handle ||
        '/s:' || sandbox_handle
    )
);

CREATE INDEX sandboxes_by_project
    ON sandboxes_current(
        domain_handle,identity_handle,project_handle,lifecycle,created_at,sandbox_handle
    );

CREATE INDEX sandboxes_by_layout
    ON sandboxes_current(
        domain_handle,identity_handle,project_handle,lifecycle,layout_digest
    );

CREATE TABLE agent_input_plans (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    inputs_rev INTEGER NOT NULL CHECK(inputs_rev>=1),
    PRIMARY KEY(session_id,branch_id),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE CASCADE
);

CREATE TABLE agent_input_plan_items (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    input_id TEXT NOT NULL,
    intent_kind TEXT NOT NULL CHECK(intent_kind IN ('followup','steer','interrupt')),
    target_turn INTEGER,
    order_key INTEGER NOT NULL CHECK(order_key>0),
    creator_handle TEXT NOT NULL,
    source_kind TEXT NOT NULL CHECK(source_kind='host'),
    last_editor_handle TEXT NOT NULL,
    payload_ref TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256)=64),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,branch_id,input_id),
    UNIQUE(session_id,branch_id,order_key),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_input_plans(session_id,branch_id) ON DELETE CASCADE,
    CHECK(
        (intent_kind='followup' AND (target_turn IS NULL OR target_turn>=1))
        OR
        (intent_kind IN ('steer','interrupt') AND target_turn>=1)
    )
);

CREATE INDEX agent_input_plan_items_order
    ON agent_input_plan_items(session_id,branch_id,order_key,input_id);

CREATE TABLE agent_input_mutation_replay (
    actor_user_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    operation TEXT NOT NULL CHECK(operation IN ('add','edit','delete','send')),
    fingerprint TEXT NOT NULL CHECK(length(fingerprint)=64),
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('prepared','applied','rejected','unknown')),
    resulting_inputs_rev INTEGER,
    result_json TEXT NOT NULL,
    note TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(actor_user_id,request_id),
    FOREIGN KEY(actor_user_id) REFERENCES users(user_id) ON DELETE RESTRICT,
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_input_plans(session_id,branch_id) ON DELETE CASCADE
);

CREATE INDEX agent_input_mutation_replay_target
    ON agent_input_mutation_replay(session_id,branch_id,updated_at,request_id);

-- Exact reverse lookup for singleton, self-authored host Sends. Never
-- infer authorship from a Queue ID or copy a label to replacement ciphertext.
CREATE TABLE self_followups (
    queue_id TEXT PRIMARY KEY,
    actor_user_id TEXT NOT NULL,
    send_id TEXT NOT NULL,
    payload_ref TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN ('unknown','human','automation','agent')),
    tags_json TEXT NOT NULL CHECK(length(tags_json)<=1585 AND json_valid(tags_json)
        AND json_type(tags_json)='array' AND json_array_length(tags_json)<=16),
    -- Original private browser delivery, independent of text attribution.
    web_receipt INTEGER REFERENCES web_requests(seq),
    FOREIGN KEY(actor_user_id,send_id)
        REFERENCES agent_input_mutation_replay(actor_user_id,request_id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
) WITHOUT ROWID;

CREATE TRIGGER self_followups_web_immutable_update BEFORE UPDATE ON self_followups
WHEN OLD.web_receipt IS NOT NULL OR NEW.web_receipt IS NOT NULL
BEGIN SELECT RAISE(ABORT,'browser delivery is immutable'); END;

CREATE TRIGGER self_followups_web_immutable_delete BEFORE DELETE ON self_followups
WHEN OLD.web_receipt IS NOT NULL
BEGIN SELECT RAISE(ABORT,'browser delivery is immutable'); END;

-- Event delivery

CREATE TABLE event_projection_state (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    store_id TEXT NOT NULL,
    restore_generation INTEGER NOT NULL CHECK(restore_generation>=1),
    generation INTEGER NOT NULL CHECK(generation>=1),
    indexed_through INTEGER NOT NULL CHECK(indexed_through>=0),
    dirty INTEGER NOT NULL CHECK(dirty IN (0,1))
);

CREATE TABLE event_projection_index (
    commit_position INTEGER PRIMARY KEY,
    event_id TEXT NOT NULL UNIQUE,
    subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 2048),
    source_ref TEXT NOT NULL CHECK(length(source_ref) BETWEEN 1 AND 2048),
    source_kind TEXT NOT NULL CHECK(
        source_kind IN ('domain','principal','project','sandbox','agent','turn','job','node')
    ),
    domain_handle TEXT NOT NULL,
    identity_handle TEXT,
    project_handle TEXT,
    sandbox_handle TEXT,
    agent_handle TEXT,
    turn_handle TEXT,
    job_handle TEXT,
    node_coordinate INTEGER,
    event_name TEXT NOT NULL CHECK(length(event_name) BETWEEN 1 AND 64),
    event_rev INTEGER NOT NULL CHECK(event_rev>=1),
    FOREIGN KEY(commit_position) REFERENCES commit_log(seq) ON DELETE RESTRICT,
    FOREIGN KEY(event_id) REFERENCES commit_log(event_id) ON DELETE RESTRICT
);

CREATE INDEX event_projection_by_subject
    ON event_projection_index(subject,commit_position);

CREATE INDEX event_projection_by_domain
    ON event_projection_index(domain_handle,commit_position);

CREATE INDEX event_projection_by_source
    ON event_projection_index(source_ref,event_rev,commit_position);

CREATE TRIGGER event_projection_insert_dirty
AFTER INSERT ON event_projection_index BEGIN
    UPDATE event_projection_state SET dirty=1 WHERE singleton=1;
END;

CREATE TRIGGER event_projection_update_dirty
AFTER UPDATE ON event_projection_index BEGIN
    UPDATE event_projection_state SET dirty=1 WHERE singleton=1;
END;

CREATE TRIGGER event_projection_delete_dirty
AFTER DELETE ON event_projection_index BEGIN
    UPDATE event_projection_state SET dirty=1 WHERE singleton=1;
END;

CREATE TABLE event_sources_current (
    source_ref TEXT PRIMARY KEY CHECK(length(source_ref) BETWEEN 1 AND 2048),
    next_event_rev INTEGER NOT NULL CHECK(next_event_rev>=1),
    updated_at INTEGER NOT NULL
);

CREATE TABLE agent_event_inputs (
    delivery_id TEXT PRIMARY KEY CHECK(length(delivery_id)=68),
    recipient_session_id TEXT NOT NULL,
    recipient_branch_id TEXT NOT NULL,
    recipient_ref TEXT NOT NULL CHECK(length(recipient_ref) BETWEEN 1 AND 2048),
    subscription_subject TEXT NOT NULL CHECK(length(subscription_subject) BETWEEN 1 AND 2048),
    subscription_generation INTEGER NOT NULL CHECK(subscription_generation>=1),
    event_id TEXT NOT NULL REFERENCES commit_log(event_id) ON DELETE RESTRICT,
    event_position INTEGER NOT NULL CHECK(event_position>=1),
    source_ref TEXT NOT NULL CHECK(length(source_ref) BETWEEN 1 AND 2048),
    source_scope_ref TEXT NOT NULL CHECK(length(source_scope_ref) BETWEEN 1 AND 2048),
    subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 2048),
    event_rev INTEGER NOT NULL CHECK(event_rev>=1),
    source_actor TEXT,
    source_turn INTEGER CHECK(source_turn IS NULL OR source_turn>=1),
    causal_root TEXT NOT NULL CHECK(length(causal_root) BETWEEN 1 AND 256),
    causal_hop INTEGER NOT NULL CHECK(causal_hop BETWEEN 0 AND 16),
    data_json TEXT CHECK(data_json IS NULL OR (json_valid(data_json) AND length(data_json)<=4096)),
    created_by TEXT NOT NULL CHECK(length(created_by) BETWEEN 1 AND 2048),
    source_access_generation BLOB NOT NULL CHECK(length(source_access_generation)=32),
    recipient_access_generation BLOB NOT NULL CHECK(length(recipient_access_generation)=32),
    created_at INTEGER NOT NULL,
    disclosure_manifest TEXT
    REFERENCES disclosure_manifest_nodes(node_digest) ON DELETE RESTRICT
    CHECK(disclosure_manifest IS NULL OR length(disclosure_manifest)=64),
    event_schema_json TEXT
    CHECK(event_schema_json IS NULL OR json_valid(event_schema_json)),
    FOREIGN KEY(recipient_session_id,recipient_branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT,
    UNIQUE(recipient_session_id,recipient_branch_id,event_id,subscription_subject,subscription_generation)
);

CREATE INDEX agent_event_inputs_recipient
    ON agent_event_inputs(recipient_session_id,recipient_branch_id,created_at,delivery_id);

CREATE INDEX agent_event_inputs_causal
    ON agent_event_inputs(causal_root,created_at,delivery_id);

CREATE TRIGGER agent_event_inputs_immutable_update
BEFORE UPDATE ON agent_event_inputs
BEGIN SELECT RAISE(ABORT,'EventInputs are immutable'); END;

CREATE TRIGGER agent_event_inputs_immutable_delete
BEFORE DELETE ON agent_event_inputs
BEGIN SELECT RAISE(ABORT,'EventInputs are immutable'); END;

CREATE TABLE event_causal_roots_current (
    root_id TEXT PRIMARY KEY CHECK(length(root_id) BETWEEN 1 AND 256),
    max_event_hop INTEGER NOT NULL CHECK(max_event_hop BETWEEN 0 AND 16),
    accepted_event_input_count INTEGER NOT NULL
        CHECK(accepted_event_input_count BETWEEN 0 AND 256),
    state TEXT NOT NULL CHECK(state IN ('active','exhausted')),
    updated_at INTEGER NOT NULL,
    CHECK((accepted_event_input_count<256 AND state='active')
       OR (accepted_event_input_count=256 AND state='exhausted'))
);

CREATE TABLE agent_event_input_audience (
    delivery_id TEXT NOT NULL
        REFERENCES agent_event_inputs(delivery_id) ON DELETE RESTRICT,
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    principal_kind TEXT NOT NULL CHECK(principal_kind IN ('user','group')),
    principal_handle TEXT NOT NULL CHECK(length(principal_handle) BETWEEN 1 AND 256),
    PRIMARY KEY(delivery_id,ordinal),
    UNIQUE(delivery_id,principal_kind,principal_handle)
);

CREATE TRIGGER agent_event_input_audience_immutable_update
BEFORE UPDATE ON agent_event_input_audience
BEGIN SELECT RAISE(ABORT,'EventInput audience is immutable'); END;

CREATE TRIGGER agent_event_input_audience_immutable_delete
BEFORE DELETE ON agent_event_input_audience
BEGIN SELECT RAISE(ABORT,'EventInput audience is immutable'); END;

CREATE TABLE event_causal_attention (
    root_id TEXT PRIMARY KEY
        REFERENCES event_causal_roots_current(root_id) ON DELETE RESTRICT,
    reason TEXT NOT NULL CHECK(reason IN ('delivery_limit','hop_limit')),
    created_at INTEGER NOT NULL
);

CREATE TRIGGER event_causal_attention_immutable_update
BEFORE UPDATE ON event_causal_attention
BEGIN SELECT RAISE(ABORT,'causal attention facts are immutable'); END;

CREATE TRIGGER event_causal_attention_immutable_delete
BEFORE DELETE ON event_causal_attention
BEGIN SELECT RAISE(ABORT,'causal attention facts are immutable'); END;

CREATE TABLE event_custom_turn_counts (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    turn_id INTEGER NOT NULL CHECK(turn_id>=1),
    published_count INTEGER NOT NULL CHECK(published_count BETWEEN 1 AND 32),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,branch_id,turn_id),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT
);

-- Sources, checkpoints and grants

CREATE TABLE sandbox_source_bindings_current (
    sandbox_id TEXT NOT NULL REFERENCES sandboxes_current(sandbox_id) ON DELETE RESTRICT,
    source_name TEXT NOT NULL CHECK(length(source_name) BETWEEN 1 AND 64
        AND source_name GLOB '[a-z]*' AND source_name NOT GLOB '*[^a-z0-9_-]*'),
    driver_key TEXT NOT NULL CHECK(length(CAST(driver_key AS BLOB)) BETWEEN 1 AND 256),
    binding_schema INTEGER NOT NULL CHECK(binding_schema BETWEEN 1 AND 4294967295),
    source_ref TEXT NOT NULL CHECK(length(CAST(source_ref AS BLOB)) BETWEEN 1 AND 2048),
    materialization TEXT NOT NULL CHECK(length(CAST(materialization AS BLOB)) BETWEEN 1 AND 2048),
    access TEXT NOT NULL CHECK(access IN ('ro','rw')),
    checkpoint_policy TEXT NOT NULL CHECK(checkpoint_policy IN ('required','ephemeral')),
    binding_rev INTEGER NOT NULL CHECK(binding_rev>=1),
    compatibility TEXT NOT NULL CHECK(compatibility IN ('compatible','recovery_required')),
    PRIMARY KEY(sandbox_id,source_name)
) WITHOUT ROWID;

CREATE TABLE checkpoints (
    checkpoint_id TEXT PRIMARY KEY,
    source_agent_ref TEXT NOT NULL,
    source_session_id TEXT NOT NULL,
    source_branch_id TEXT NOT NULL,
    history_base_id TEXT NOT NULL,
    history_head TEXT NOT NULL,
    source_coverage TEXT NOT NULL CHECK(source_coverage IN ('auto_all_required','selected','none')),
    lifecycle TEXT NOT NULL CHECK(lifecycle IN ('live','retired')),
    note TEXT CHECK(note IS NULL OR length(CAST(note AS BLOB)) BETWEEN 1 AND 2048),
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    request_id TEXT NOT NULL CHECK(length(CAST(request_id AS BLOB)) BETWEEN 1 AND 256),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint)=64),
    -- A tombstone keeps its original history identity but is not a GC root.
    live_history_base_id TEXT GENERATED ALWAYS AS (
        CASE WHEN lifecycle='live' THEN history_base_id END
    ) STORED REFERENCES history_bases(base_id) ON DELETE RESTRICT,
    FOREIGN KEY(source_session_id,source_branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT,
    UNIQUE(created_by,request_id)
);

CREATE INDEX checkpoints_by_agent ON checkpoints(source_session_id,source_branch_id,created_at,checkpoint_id);

CREATE INDEX checkpoints_live_history ON checkpoints(live_history_base_id) WHERE live_history_base_id IS NOT NULL;

CREATE TRIGGER checkpoints_immutable_update
BEFORE UPDATE ON checkpoints
WHEN OLD.lifecycle<>'live' OR NEW.lifecycle<>'retired'
    OR NEW.checkpoint_id IS NOT OLD.checkpoint_id
    OR NEW.source_agent_ref IS NOT OLD.source_agent_ref
    OR NEW.source_session_id IS NOT OLD.source_session_id
    OR NEW.source_branch_id IS NOT OLD.source_branch_id
    OR NEW.history_base_id IS NOT OLD.history_base_id
    OR NEW.history_head IS NOT OLD.history_head
    OR NEW.source_coverage IS NOT OLD.source_coverage
    OR NEW.note IS NOT OLD.note
    OR NEW.created_by IS NOT OLD.created_by
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.request_id IS NOT OLD.request_id
    OR NEW.request_fingerprint IS NOT OLD.request_fingerprint
BEGIN SELECT RAISE(ABORT,'checkpoint identity is immutable'); END;

CREATE TRIGGER checkpoints_replay_retained
BEFORE DELETE ON checkpoints
BEGIN SELECT RAISE(ABORT,'checkpoint replay identity is retained'); END;

CREATE TABLE checkpoint_sources (
    checkpoint_id TEXT NOT NULL REFERENCES checkpoints(checkpoint_id) ON DELETE RESTRICT,
    source_name TEXT NOT NULL CHECK(length(source_name) BETWEEN 1 AND 64
        AND source_name GLOB '[a-z]*' AND source_name NOT GLOB '*[^a-z0-9_-]*'),
    driver_key TEXT NOT NULL CHECK(length(CAST(driver_key AS BLOB)) BETWEEN 1 AND 256),
    anchor_schema INTEGER NOT NULL CHECK(anchor_schema BETWEEN 1 AND 4294967295),
    source_ref TEXT NOT NULL CHECK(length(CAST(source_ref AS BLOB)) BETWEEN 1 AND 2048),
    captured_access TEXT NOT NULL CHECK(captured_access IN ('ro','rw')),
    captured_checkpoint_policy TEXT NOT NULL CHECK(captured_checkpoint_policy IN ('required','ephemeral')),
    anchor_identity TEXT NOT NULL CHECK(length(CAST(anchor_identity AS BLOB)) BETWEEN 1 AND 2048),
    retention TEXT NOT NULL CHECK(length(CAST(retention AS BLOB)) BETWEEN 1 AND 2048),
    anchor_fields_json TEXT NOT NULL CHECK(json_valid(anchor_fields_json)
        AND length(CAST(anchor_fields_json AS BLOB)) BETWEEN 2 AND 262144),
    compatibility TEXT NOT NULL CHECK(compatibility IN ('compatible','recovery_required')),
    PRIMARY KEY(checkpoint_id,source_name)
) WITHOUT ROWID;

CREATE TRIGGER checkpoint_sources_immutable_update
BEFORE UPDATE OF checkpoint_id,source_name,driver_key,anchor_schema,source_ref,
    captured_access,captured_checkpoint_policy,anchor_identity,retention,anchor_fields_json
ON checkpoint_sources
BEGIN SELECT RAISE(ABORT,'checkpoint source anchors are immutable'); END;

CREATE TRIGGER checkpoint_sources_live_retention
BEFORE DELETE ON checkpoint_sources
WHEN EXISTS(SELECT 1 FROM checkpoints WHERE checkpoint_id=OLD.checkpoint_id AND lifecycle='live')
BEGIN SELECT RAISE(ABORT,'live checkpoint retains its source anchors'); END;

CREATE TABLE agent_sandbox_grants_current (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    sandbox_id TEXT NOT NULL REFERENCES sandboxes_current(sandbox_id) ON DELETE RESTRICT,
    grant_rev INTEGER NOT NULL CHECK(grant_rev>=1),
    state TEXT NOT NULL CHECK(state IN ('active','revoked')),
    policy_ref TEXT NOT NULL CHECK(length(CAST(policy_ref AS BLOB)) BETWEEN 1 AND 512),
    policy_digest BLOB NOT NULL CHECK(length(policy_digest)=32),
    authority_ref TEXT NOT NULL CHECK(length(CAST(authority_ref AS BLOB)) BETWEEN 1 AND 512),
    authority_generation INTEGER NOT NULL CHECK(authority_generation>=1),
    actor_principal TEXT NOT NULL CHECK(length(actor_principal) BETWEEN 1 AND 128),
    actor_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    access_generation BLOB NOT NULL CHECK(length(access_generation)=32),
    source_pins_json TEXT NOT NULL CHECK(json_valid(source_pins_json)
        AND json_type(source_pins_json)='array'
        AND json_array_length(source_pins_json)<=1024
        AND length(CAST(source_pins_json AS BLOB))<=6291456),
    PRIMARY KEY(session_id,branch_id,sandbox_id),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT
) WITHOUT ROWID;

CREATE TABLE agent_vault_grants_current (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
    grant_rev INTEGER NOT NULL CHECK(grant_rev>=1),
    provider_id TEXT NOT NULL CHECK(json_valid(provider_id) AND length(provider_id)<=512),
    entry_ref TEXT NOT NULL CHECK(length(entry_ref) BETWEEN 1 AND 512),
    projection TEXT NOT NULL CHECK(projection IN ('broker','socket','file','env')),
    scope TEXT NOT NULL CHECK(length(scope) BETWEEN 1 AND 512),
    authority_ref TEXT NOT NULL CHECK(length(authority_ref) BETWEEN 1 AND 512),
    authority_generation INTEGER NOT NULL CHECK(authority_generation>=1),
    actor_principal TEXT NOT NULL CHECK(length(actor_principal) BETWEEN 1 AND 128),
    actor_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    access_generation BLOB NOT NULL CHECK(length(access_generation)=32),
    store_id TEXT NOT NULL,
    restore_generation INTEGER NOT NULL CHECK(restore_generation>=1),
    PRIMARY KEY(session_id,branch_id,name),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT
) WITHOUT ROWID;

-- Audit and context disclosure

CREATE TABLE audit (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT REFERENCES sessions(id),
    project_ref TEXT,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    data_json TEXT NOT NULL CHECK(json_valid(data_json)),
    created_at INTEGER NOT NULL,
    CHECK((session_id IS NOT NULL AND project_ref IS NULL)
       OR (session_id IS NULL AND project_ref IS NOT NULL
           AND action='construction.preparation'))
);

CREATE INDEX audit_by_session ON audit(session_id,seq);

CREATE INDEX construction_receipt_replay ON audit(
    json_extract(data_json,'$.scope'),
    json_extract(data_json,'$.operation'),
    json_extract(data_json,'$.request_id'),
    seq DESC
) WHERE action='construction.preparation';

CREATE UNIQUE INDEX construction_source_prepare_id ON audit(
    json_extract(data_json,'$.sources.prepare_id')
) WHERE action='construction.preparation'
    AND json_extract(data_json,'$.state')='prepared'
    AND json_type(data_json,'$.sources')='object';

CREATE TRIGGER audit_immutable_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT,'audit is immutable'); END;

CREATE TRIGGER audit_immutable_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT,'audit is immutable'); END;

CREATE TABLE context_plan_disclosure (
    plan_id TEXT PRIMARY KEY REFERENCES context_plans(id),
    manifest_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest)
);

CREATE TRIGGER context_plan_disclosure_immutable_update BEFORE UPDATE ON context_plan_disclosure BEGIN
    SELECT RAISE(ABORT,'context disclosure is immutable');
END;

CREATE TRIGGER context_plan_disclosure_immutable_delete BEFORE DELETE ON context_plan_disclosure BEGIN
    SELECT RAISE(ABORT,'context disclosure is immutable');
END;

CREATE TABLE node_context_disclosure (
    node_id TEXT PRIMARY KEY REFERENCES nodes(id),
    manifest_digest TEXT NOT NULL REFERENCES disclosure_manifest_nodes(node_digest)
);

CREATE TRIGGER node_context_disclosure_immutable_update BEFORE UPDATE ON node_context_disclosure BEGIN
    SELECT RAISE(ABORT,'context disclosure is immutable');
END;

CREATE TRIGGER node_context_disclosure_immutable_delete BEFORE DELETE ON node_context_disclosure BEGIN
    SELECT RAISE(ABORT,'context disclosure is immutable');
END;

-- Harnesses and quiescence

CREATE TABLE harness_candidates (
    revision TEXT PRIMARY KEY CHECK(length(revision) BETWEEN 1 AND 128),
    owner_user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE RESTRICT,
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    project_ref TEXT NOT NULL,
    digest TEXT NOT NULL CHECK(length(digest)=64),
    payload_ref_1 TEXT NOT NULL CHECK(length(payload_ref_1)=68),
    payload_ref_2 TEXT CHECK(payload_ref_2 IS NULL OR length(payload_ref_2)=68),
    payload_bytes INTEGER NOT NULL CHECK(payload_bytes BETWEEN 1 AND 131072),
    created_at INTEGER NOT NULL,
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT,
    UNIQUE(owner_user_id,session_id,branch_id,digest),
    CHECK((payload_bytes>65536)=(payload_ref_2 IS NOT NULL))
);

CREATE TRIGGER harness_candidates_immutable_update BEFORE UPDATE ON harness_candidates BEGIN
    SELECT RAISE(ABORT,'harness candidates are immutable');
END;

CREATE TRIGGER harness_candidates_immutable_delete BEFORE DELETE ON harness_candidates BEGIN
    SELECT RAISE(ABORT,'harness candidates are immutable');
END;

CREATE TABLE run_harness (
    run_id TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE RESTRICT,
    revision TEXT REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
    binding_revision INTEGER NOT NULL,
    CHECK((revision IS NULL AND binding_revision=0)
       OR (revision IS NOT NULL AND binding_revision>0))
);

CREATE TRIGGER run_harness_immutable_update BEFORE UPDATE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;

CREATE TRIGGER run_harness_immutable_delete BEFORE DELETE ON run_harness BEGIN
    SELECT RAISE(ABORT,'admitted harness identity is immutable');
END;

CREATE TABLE pipeline_harness_constraints (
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

CREATE TABLE routing_harness_constraints (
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

CREATE TABLE context_prompt_projections (
    prompt_node TEXT PRIMARY KEY NOT NULL REFERENCES nodes(id),
    artifact_ids_json TEXT NOT NULL CHECK (
        json_valid(artifact_ids_json)
        AND json_type(artifact_ids_json)='array'
        AND json_array_length(artifact_ids_json)<=8
    ),
    prefix_bytes_json TEXT CHECK (
    prefix_bytes_json IS NULL OR (
        json_valid(prefix_bytes_json)
        AND json_type(prefix_bytes_json)='array'
        AND json_array_length(prefix_bytes_json)=json_array_length(artifact_ids_json)
    )
)
);

CREATE TRIGGER prompt_projection_immutable_update BEFORE UPDATE ON context_prompt_projections
BEGIN SELECT RAISE(ABORT,'prompt context projection immutable'); END;

CREATE TRIGGER prompt_projection_immutable_delete BEFORE DELETE ON context_prompt_projections
BEGIN SELECT RAISE(ABORT,'prompt context projection immutable'); END;

-- Event readers, sources and handlers

CREATE TABLE event_read_checkpoint_key (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    secret BLOB NOT NULL CHECK (typeof(secret) = 'blob' AND length(secret) = 32)
);

CREATE TABLE pipeline_schedule_event_routes (
    schedule_id TEXT PRIMARY KEY REFERENCES pipeline_schedules(id) ON DELETE CASCADE,
    agent_ref TEXT NOT NULL,
    access_generation BLOB NOT NULL CHECK(length(access_generation)=32),
    restore_generation INTEGER NOT NULL,
    writer_epoch INTEGER NOT NULL
);

CREATE TABLE pipeline_schedule_event_facts (
    occurrence_id TEXT PRIMARY KEY REFERENCES pipeline_schedule_occurrences(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK(status IN ('published','withheld'))
);

CREATE TABLE durable_source_jobs (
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

CREATE INDEX durable_source_jobs_due ON durable_source_jobs(origin_ref,next_check_ms,job_ref)
  WHERE state='waiting' AND next_check_ms IS NOT NULL;

CREATE INDEX durable_source_jobs_file ON durable_source_jobs(origin_ref,created_by,job_ref)
  WHERE state='waiting' AND source_binding IS NOT NULL;

CREATE INDEX durable_source_jobs_origin ON durable_source_jobs(origin_ref) WHERE state='waiting';

CREATE TABLE durable_source_cancellations (
    request_id TEXT PRIMARY KEY,
    job_ref TEXT NOT NULL REFERENCES durable_source_jobs(job_ref)
);

CREATE TABLE file_change_details (
    event_id TEXT PRIMARY KEY REFERENCES commit_log(event_id) ON DELETE CASCADE,
    data TEXT NOT NULL CHECK(json_valid(data) AND length(CAST(data AS BLOB))<=4096)
);

CREATE TRIGGER file_change_detail_immutable BEFORE UPDATE ON file_change_details BEGIN
    SELECT RAISE(ABORT,'file change detail immutable');
END;

CREATE TRIGGER file_change_detail_retained BEFORE DELETE ON file_change_details
WHEN EXISTS(SELECT 1 FROM commit_log WHERE event_id=OLD.event_id) BEGIN
    SELECT RAISE(ABORT,'file change marker still retained');
END;

CREATE TABLE web_input_parts (
    receipt INTEGER NOT NULL REFERENCES web_requests(seq),
    position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 31),
    content BLOB NOT NULL CHECK(typeof(content)='blob' AND length(content) BETWEEN 1 AND 33554432),
    PRIMARY KEY(receipt,position)
) WITHOUT ROWID;

CREATE TRIGGER web_input_parts_immutable_update BEFORE UPDATE ON web_input_parts
BEGIN SELECT RAISE(ABORT,'web input parts are immutable'); END;

CREATE TRIGGER web_input_parts_immutable_delete BEFORE DELETE ON web_input_parts
BEGIN SELECT RAISE(ABORT,'web input parts are immutable'); END;

CREATE TABLE agent_extension_state_log (
    session_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    extension_id TEXT NOT NULL CHECK(length(extension_id) BETWEEN 1 AND 48),
    state_key TEXT NOT NULL CHECK(length(state_key) BETWEEN 1 AND 48),
    seq INTEGER NOT NULL CHECK(typeof(seq)='integer' AND seq>0),
    schema_version INTEGER NOT NULL CHECK(schema_version BETWEEN 1 AND 4294967295),
    semantic_contract TEXT NOT NULL CHECK(length(semantic_contract) BETWEEN 1 AND 256),
    value BLOB NOT NULL CHECK(typeof(value)='blob' AND length(value) BETWEEN 1 AND 65536),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(session_id,branch_id,extension_id,state_key,seq),
    FOREIGN KEY(session_id,branch_id)
        REFERENCES agent_state_current(session_id,branch_id) ON DELETE RESTRICT
) WITHOUT ROWID;

CREATE TRIGGER agent_extension_state_immutable_update BEFORE UPDATE ON agent_extension_state_log
BEGIN SELECT RAISE(ABORT,'Agent extension State is immutable'); END;

CREATE TRIGGER agent_extension_state_immutable_delete BEFORE DELETE ON agent_extension_state_log
BEGIN SELECT RAISE(ABORT,'Agent extension State is immutable'); END;

CREATE TABLE event_handler_cursors_current (
    extension_id TEXT NOT NULL CHECK(length(extension_id) BETWEEN 1 AND 48),
    handler_id TEXT NOT NULL CHECK(length(handler_id) BETWEEN 1 AND 48),
    handler_schema_version INTEGER NOT NULL CHECK(handler_schema_version>=1),
    registration_revision INTEGER NOT NULL CHECK(registration_revision>=1),
    pattern TEXT NOT NULL CHECK(length(pattern) BETWEEN 1 AND 2048),
    selector_sha256 BLOB NOT NULL CHECK(length(selector_sha256)=32),
    activation_generation INTEGER NOT NULL CHECK(activation_generation>=1),
    state TEXT NOT NULL CHECK(state IN ('active','suspended','lagged')),
    service_principal TEXT NOT NULL CHECK(length(service_principal) BETWEEN 1 AND 2048),
    authority_ref TEXT NOT NULL CHECK(length(authority_ref) BETWEEN 1 AND 256),
    authority_generation INTEGER NOT NULL CHECK(authority_generation>=1),
    store_id TEXT NOT NULL,
    restore_generation INTEGER NOT NULL CHECK(restore_generation>=1),
    placement_kind TEXT NOT NULL CHECK(placement_kind IN ('agent','project','universe','group','sandbox')),
    placement_ref TEXT NOT NULL CHECK(length(placement_ref) BETWEEN 1 AND 2048),
    placement_token BLOB NOT NULL CHECK(length(placement_token)=32),
    baseline_position INTEGER NOT NULL CHECK(baseline_position>=0),
    scan_position INTEGER NOT NULL CHECK(scan_position>=0),
    last_acked_receipt_id TEXT CHECK(last_acked_receipt_id IS NULL OR length(last_acked_receipt_id)=68),
    lag_reason TEXT CHECK(lag_reason IS NULL OR length(lag_reason)<=256),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(extension_id,handler_id)
);

CREATE INDEX event_handler_cursors_state_scan
    ON event_handler_cursors_current(state,scan_position,extension_id,handler_id);

CREATE TABLE event_handler_receipts_current (
    extension_id TEXT NOT NULL,
    handler_id TEXT NOT NULL,
    activation_generation INTEGER NOT NULL CHECK(activation_generation>=1),
    receipt_id TEXT NOT NULL UNIQUE CHECK(length(receipt_id)=68),
    event_id TEXT NOT NULL REFERENCES commit_log(event_id) ON DELETE RESTRICT,
    event_position INTEGER NOT NULL CHECK(event_position>=1),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(extension_id,handler_id),
    FOREIGN KEY(extension_id,handler_id)
        REFERENCES event_handler_cursors_current(extension_id,handler_id)
        ON DELETE CASCADE
);

CREATE TABLE event_subscriptions_current (
    recipient_ref TEXT NOT NULL CHECK(length(recipient_ref) BETWEEN 1 AND 2048),
    subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 2048),
    placement_kind TEXT NOT NULL CHECK(placement_kind IN ('agent','project','universe','group','sandbox')),
    placement_ref TEXT NOT NULL CHECK(length(placement_ref) BETWEEN 1 AND 2048),
    placement_token BLOB NOT NULL CHECK(length(placement_token)=32),
    store_id TEXT NOT NULL CHECK(length(store_id)>=1),
    restore_generation INTEGER NOT NULL CHECK(restore_generation>=1),
    generation INTEGER NOT NULL CHECK(generation>=1),
    baseline_position INTEGER NOT NULL CHECK(baseline_position>=0),
    scan_position INTEGER NOT NULL CHECK(scan_position>=baseline_position),
    created_by TEXT NOT NULL CHECK(length(created_by) BETWEEN 1 AND 2048),
    authority_ref TEXT NOT NULL CHECK(length(authority_ref) BETWEEN 1 AND 256),
    recipient_permission TEXT NOT NULL CHECK(recipient_permission IN ('control','manage')),
    recipient_access_generation BLOB NOT NULL CHECK(length(recipient_access_generation)=32),
    recipient_grant_revision INTEGER NOT NULL CHECK(recipient_grant_revision>=1),
    recipient_acl_revision INTEGER NOT NULL CHECK(recipient_acl_revision>=1),
    recipient_is_owner INTEGER NOT NULL CHECK(recipient_is_owner IN (0,1)),
    state TEXT NOT NULL CHECK(state IN ('active','lagged','disabled')),
    lag_reason TEXT CHECK(lag_reason IS NULL OR length(lag_reason) BETWEEN 1 AND 256),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(recipient_ref,subject),
    CHECK((state='lagged' AND lag_reason IS NOT NULL)
       OR (state<>'lagged' AND lag_reason IS NULL))
);

CREATE INDEX event_subscriptions_recipient_state
    ON event_subscriptions_current(recipient_ref,state,subject);

CREATE TABLE event_one_shot_subscriptions (
    recipient_ref TEXT NOT NULL,
    subject TEXT NOT NULL,
    generation INTEGER NOT NULL CHECK(generation>=1),
    created_by TEXT NOT NULL,
    authority_ref TEXT NOT NULL,
    delivery_id TEXT UNIQUE REFERENCES agent_event_inputs(delivery_id) ON DELETE RESTRICT,
    PRIMARY KEY(recipient_ref,subject,generation),
    FOREIGN KEY(recipient_ref,subject)
        REFERENCES event_subscriptions_current(recipient_ref,subject) ON DELETE RESTRICT
);

-- Singletons. Each Store owns independent identity and authority roots.
INSERT INTO context_meta VALUES ('authority', 'a_' || lower(hex(randomblob(16))));
INSERT INTO store_meta(key, value) VALUES
    ('store_id', 'store_' || lower(hex(randomblob(16)))),
    ('restore_generation', '1'),
    ('coordination_schema', '2'),
    ('local_machine_id', 'mach_' || lower(hex(randomblob(16)))),
    ('local_node_id', 'node_' || lower(hex(randomblob(16))));
INSERT INTO machines(machine_id, authority_store_id, node_id, display_name, kind, status, created_at)
    SELECT (SELECT value FROM store_meta WHERE key='local_machine_id'),
           (SELECT value FROM store_meta WHERE key='store_id'),
           (SELECT value FROM store_meta WHERE key='local_node_id'),
           'Local', 'local', 'active', 0;
INSERT INTO local_maintenance_lease(singleton, generation, state, updated_at)
    VALUES (1, 0, 'idle', 0);
