-- Exact metadata subscriptions reuse original EventInput and wake custody.
-- Canonical source scopes are disjoint Agent, Group and Sandbox references.
ALTER TABLE agent_event_inputs RENAME COLUMN source_agent_ref TO source_scope_ref;

CREATE TABLE event_subscriptions_next(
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
INSERT INTO event_subscriptions_next
SELECT recipient_ref,subject,placement_kind,placement_ref,placement_token,
       store_id,restore_generation,generation,baseline_position,scan_position,
       created_by,authority_ref,recipient_permission,recipient_access_generation,
       recipient_grant_revision,recipient_acl_revision,recipient_is_owner,
       state,lag_reason,created_at,updated_at
FROM event_subscriptions_current;

CREATE TABLE event_legacy_subscription_compat_next(
    recipient_ref TEXT NOT NULL,
    subject TEXT NOT NULL,
    source_ref TEXT NOT NULL CHECK(length(source_ref) BETWEEN 1 AND 2048),
    event_name TEXT NOT NULL CHECK(event_name IN ('result','settled','attention')),
    legacy_generation INTEGER NOT NULL CHECK(legacy_generation>=1),
    mode TEXT NOT NULL CHECK(mode IN ('auto','queue','steer','interrupt')),
    cutover_rev INTEGER NOT NULL CHECK(cutover_rev>=1),
    shadow_existing INTEGER NOT NULL CHECK(shadow_existing IN (0,1)),
    legacy_created_by TEXT NOT NULL CHECK(length(legacy_created_by) BETWEEN 1 AND 2048),
    legacy_authority_ref TEXT NOT NULL CHECK(length(legacy_authority_ref) BETWEEN 1 AND 256),
    created_at INTEGER NOT NULL,
    PRIMARY KEY(recipient_ref,subject),
    FOREIGN KEY(recipient_ref,subject)
        REFERENCES event_subscriptions_next(recipient_ref,subject)
        ON DELETE CASCADE
);

INSERT INTO event_legacy_subscription_compat_next
SELECT recipient_ref,subject,source_ref,event_name,legacy_generation,mode,cutover_rev,
       shadow_existing,legacy_created_by,legacy_authority_ref,created_at
FROM event_legacy_subscription_compat;

CREATE TABLE event_one_shot_subscriptions_next(
    recipient_ref TEXT NOT NULL,
    subject TEXT NOT NULL,
    generation INTEGER NOT NULL CHECK(generation>=1),
    created_by TEXT NOT NULL,
    authority_ref TEXT NOT NULL,
    delivery_id TEXT UNIQUE REFERENCES agent_event_inputs(delivery_id) ON DELETE RESTRICT,
    PRIMARY KEY(recipient_ref,subject,generation),
    FOREIGN KEY(recipient_ref,subject)
        REFERENCES event_subscriptions_next(recipient_ref,subject) ON DELETE RESTRICT
);

INSERT INTO event_one_shot_subscriptions_next
SELECT recipient_ref,subject,generation,created_by,authority_ref,delivery_id
FROM event_one_shot_subscriptions;

DROP TABLE event_one_shot_subscriptions;
DROP TABLE event_legacy_subscription_compat;
DROP INDEX event_subscriptions_recipient_state;
DROP TABLE event_subscriptions_current;
ALTER TABLE event_subscriptions_next RENAME TO event_subscriptions_current;
ALTER TABLE event_legacy_subscription_compat_next RENAME TO event_legacy_subscription_compat;
ALTER TABLE event_one_shot_subscriptions_next RENAME TO event_one_shot_subscriptions;
CREATE INDEX event_subscriptions_recipient_state
    ON event_subscriptions_current(recipient_ref,state,subject);
