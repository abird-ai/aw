-- Only one-shot generations need extra custody. Existing subscriptions repeat.
-- The accepted input and its original wake authority survive rearming the rule.
CREATE TABLE event_one_shot_subscriptions(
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

-- Rename only the exact pre-existing hidden host grant. Its persisted digest,
-- source, epochs and authority revision still fence every recovered delivery.
UPDATE agent_job_wake_admissions SET tool_name='constructor_wake'
WHERE tool_name='jobs_subscribe' AND is_visible=0 AND source_kind='host' AND effect='control';
