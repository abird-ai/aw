-- Find outstanding work through its original target and operation owners.
CREATE INDEX context_plans_by_target
    ON context_plans(target_session,json_extract(body,'$.target.branch_id'));
CREATE INDEX context_operations_by_plan_state
    ON context_operations(plan_id,state);
