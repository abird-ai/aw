-- Records in the formats written by the retired workflow executors.
CREATE TEMP VIEW origin AS
SELECT d.id AS root, d.created_by_user_id AS user, r.id AS run, r.session_id AS session,
       r.branch_id AS branch, r.turn_id AS turn, r.identity_json AS identity,
       r.produced_from_head AS head, r.produced_from_revision AS rev,
       lower(hex(zeroblob(32))) AS digest
FROM delegation_roots d JOIN runs r
  ON (d.root_session_id,d.root_branch_id,d.root_turn_id)=(r.session_id,r.branch_id,r.turn_id);

INSERT INTO routing_strategies(id,owner_user_id,name,status,created_at)
SELECT 'route',user,'route','active',1 FROM origin;
INSERT INTO routing_strategy_revisions(revision_id,strategy_id,revision_no,definition_sha256,
                                       definition_json,created_by_user_id,created_at)
SELECT 'route-v1','route',1,digest,json_object(
    'name','route','role','planner','mode','fixed','fixed_target','target','candidates',json_array(json_object(
        'id','target','model',json_extract(identity,'$.model'),'account_id',json_extract(identity,'$.account_id'),
        'destination_fingerprint',digest,'description','archive fixture'))),user,1 FROM origin;
UPDATE delegation_roots SET model_attempts_started=4,model_attempts_finished=2,
    input_tokens_known=17,output_tokens_known=9,planner_routing_revision_id='route-v1',
    guardian_routing_revision_id='route-v1';

INSERT INTO team_templates(id,name,owner_user_id,status,created_at)
SELECT 'team','archived team',user,'active',1 FROM origin;
INSERT INTO team_template_revisions(revision_id,team_id,revision_no,definition_sha256,
                                    definition_json,created_by_user_id,created_at)
SELECT 'team-v1','team',1,digest,
       '{"name":"archived team","members":[{"id":"one","role":"specialist","instruction":"read"},{"id":"two","role":"specialist","instruction":"compare"}]}',
       user,1 FROM origin;
INSERT INTO team_runs(id,revision_id,actor_user_id,parent_session_id,parent_branch_id,
                      parent_turn_id,state,task_sha256,publisher_kind,created_at,started_at)
SELECT 'team-run','team-v1',user,session,branch,turn,'running',digest,'parent_agent',1,2 FROM origin;
INSERT INTO team_run_members(team_run_id,member_id,ordinal,role,state)
VALUES('team-run','one',0,'specialist','pending'), ('team-run','two',1,'specialist','pending');

WITH old(id,state,started_at,planned_at,proposal) AS (
    VALUES ('plan-queued','admitted',NULL,NULL,NULL), ('plan-sent','started',2,NULL,NULL),
           ('plan-running','running',2,3,'{"tasks":[{"id":"one","role":"specialist","task":"read"}]}')
)
INSERT INTO planner_operations(id,root_id,actor_user_id,parent_session_id,parent_branch_id,
    parent_turn_id,parent_branch_head,parent_branch_revision,strategy_revision_id,
    planner_identity_json,input_sha256,evidence_json,state,created_at,started_at,planned_at,proposal_json)
SELECT id,root,user,session,branch,turn,head,rev,'route-v1',identity,digest,
       '{"task":"read","allowed_roles":["specialist"],"max_tasks":1}',state,1,started_at,planned_at,proposal
FROM old,origin;
INSERT INTO planner_task_runs(planner_operation_id,task_id,ordinal,role,dependencies_json,state)
VALUES ('plan-running','one',0,'specialist','[]','pending');

WITH old(id,state,started_at,settled_at,verdict) AS (
    VALUES ('review-queued','admitted',NULL,NULL,NULL), ('review-sent','started',2,NULL,NULL),
           ('review-done','waiting_human',2,3,'{"decision":"needs_human","reason_code":"human_gate","summary":"Needs approval."}')
)
INSERT INTO review_operations(id,root_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
    source_kind,source_id,source_sha256,strategy_revision_id,parent_identity_json,guardian_identity_json,
    input_sha256,policy_sha256,policy_text,objective_sha256,state,created_at,started_at,settled_at,verdict_sha256,verdict_json)
SELECT id,root,user,session,branch,turn,'planner',id||'-source',digest,'route-v1',identity,identity,
       digest,digest,'policy',digest,state,1,started_at,settled_at,
       CASE WHEN verdict IS NOT NULL THEN digest END,verdict
FROM old,origin;
INSERT INTO review_human_approvals(review_operation_id,state,requested_by_user_id,decided_by_user_id,created_at,decided_at)
SELECT 'review-done','approved',user,user,3,4 FROM origin;
INSERT INTO review_release_receipts(review_operation_id,source_sha256,basis,released_by_user_id,created_at)
SELECT 'review-done',digest,'human_approved',user,4 FROM origin;

-- The sent review predates native harness admission capture. The sent planner
-- explicitly recorded fixed-host selection at its original paid ordinal.
INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,schema_version,payload_json,created_at)
SELECT 'planner-start-event',(SELECT value FROM store_meta WHERE key='store_id'),'planner-start-tx',
       'planner.started','planner_operation','plan-sent',1,
       json_object('schema',1,'sync_scope','local','operation_id','plan-sent','root_id',root,
                   'parent_run_id',run,'session_id',session,'branch_id',branch,'turn_id',turn,
                   'ordinal',3,'agent_ref',NULL,'native_harness',NULL),2
FROM origin;
