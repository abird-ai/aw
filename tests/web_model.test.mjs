import test from 'node:test';
import assert from 'node:assert/strict';
import { exchangeDrafts } from '../web/src/branch-drafts.js';
import { randomUUID, acceptSnapshot, acceptDelta, canSend, pendingCancelTarget, pendingSteerTarget, questionCallIds, canAnswerQuestion, restoreSteerIds, steerStatus, followupStatus, followupSettlement, followupResumeTarget, followupInspectionTarget, stoppedQuestionInspectionTarget, canSteerText, isSubmitKey, submission, utf8Bytes, MAX_PROMPT_BYTES, accountChoices, draftTargetChanged, submissionSettled, principalLabel, toolRecordLabel, restorePromptId, confirmedPromptReceipt, canRetryPrompt } from '../web/model.js';
const snapshot = (extra={}) => ({ instance:'i', sequence:0, revision:0, turns:[], model:'fixture', profile:'test', pending:null, ...extra });
test('LAN HTTP request IDs work without secure-context randomUUID', () => {
  const source = { getRandomValues: bytes => bytes.fill(0xff) };
  assert.equal(randomUUID(source), 'ffffffff-ffff-4fff-bfff-ffffffffffff');
});
test('send disabled before pairing', () => assert.equal(canSend(null,false,'hello'),false));
test('send disabled while busy', () => {
  assert.equal(canSend(snapshot({busy:true}),false,'hello'),false);
  assert.equal(canSend(snapshot({pending:{run_id:1}}),false,'hello'),false);
});
test('Stop binds the observed web receipt and owner even when a successor reuses the receipt number', () => {
  const first = snapshot({pending: {run_id: 1}});
  const target = pendingCancelTarget(first);
  assert.deepEqual(target, {run_id: 1, expected_instance: 'i'});
  assert.notDeepEqual(target, pendingCancelTarget(snapshot({...first, instance: 'other'})));
  assert.notDeepEqual(target, pendingCancelTarget(snapshot({pending: {run_id: 2}})));
  assert.equal(pendingCancelTarget(snapshot({busy: true})), null);
});
test('Steer requires the original Actor Turn and its supported text envelope', () => {
  const pending = {run_id: 9, steer: {request_id: 'original', turn_id: 4}};
  assert.deepEqual(pendingSteerTarget(snapshot({pending})), {
    expected_instance: 'i', run_id: 9, request_id: 'original', turn_id: 4,
  });
  for (const steer of [null, {request_id: 'original'}, {request_id: 'a/b', turn_id: 4}]) {
    assert.equal(pendingSteerTarget(snapshot({pending: {...pending, steer}})), null);
  }
  assert.equal(canSteerText('🐦'.repeat(16384)), true);
  assert.equal(canSteerText('🐦'.repeat(16384) + 'x'), false);
  assert.equal(canSteerText('line one\n\tline two'), true);
  for (const text of ['   ', 'one\r\ntwo', '\u0085next']) assert.equal(canSteerText(text), false);
});
test('inline question candidates use successful ordinary ask_user calls and keep free text bounded', () => {
  const ask = {call:{id:'call:1',name:'ask_user'}, effect:'control', status:'succeeded',
    output:{is_error:false,truncated:false}};
  assert.deepEqual(questionCallIds([ask, {...ask, status:'running'}, {...ask, authored_call_v1:{}},
    {...ask, call:{id:'call:2',name:'mcp__demo__ask_user'}}, {...ask, effect:'read'},
    {...ask, output:{is_error:true}}, {...ask, call:{name:'ask_user',id:'bad id'}}]), ['call:1']);
  assert.equal(canAnswerQuestion('🪶'.repeat(1024)), true);
  for (const invalid of [' ', 'a\u0000b', '🪶'.repeat(1025)]) assert.equal(canAnswerQuestion(invalid), false);
});
test('restored steer identifiers cannot turn a status lookup into a send', () => {
  const ids = {request_id: 'original', key: '00112233-4455-4677-8899-aabbccddeeff'};
  const stored = JSON.stringify({...ids, action: 'send', expected_instance: 'owner', text: 'old draft'});
  assert.deepEqual(restoreSteerIds(stored), ids);
  assert.equal(restoreSteerIds('broken'), null);
  assert.equal(restoreSteerIds(JSON.stringify({...ids, key: false})), null);
});
test('only a confirmed Add is staged and a Send remains distinct from delivery', () => {
  assert.equal(steerStatus({}), 'missing');
  for (const state of ['prepared', 'rejected', 'unknown']) {
    assert.equal(steerStatus({add: {state}}), state);
  }
  const add = {state: 'applied'};
  assert.equal(steerStatus({add}), 'staged');
  assert.equal(steerStatus({add, send: {state: 'unknown'}}), 'unknown');
  assert.equal(steerStatus({add, send: {state: 'applied'}, delivery: 'accepted'}), 'accepted');
});
test('follow-up publication, queue acceptance and settlement remain distinct', () => {
  const add = {state: 'applied'}, send = {state: 'applied'};
  assert.equal(followupStatus({add}), 'staged');
  assert.equal(followupStatus({add, send: {state: 'unknown'}}), 'unknown');
  assert.equal(followupStatus({add, send, queue:null}), 'published');
  for (const state of ['pending', 'claimed', 'accepted', 'settled', 'deleted', 'inspected']) {
    assert.equal(followupStatus({add, send, queue:{state}}), state);
  }
});
test('settled delivery needs its own visible Turn to confirm completion', () => {
  const saved = {session_id:'s', branch_id:'b'};
  const receipt = {...saved, queue:{state:'settled', turn_id:4}};
  const view = snapshot({saved, turns:[{id:4, outcome:'failed'}, {id:5, outcome:'completed'}]});
  assert.match(followupSettlement(view,receipt), /Turn 4 failed/);
  assert.match(followupSettlement({...view, saved:{...saved,branch_id:'other'}},receipt), /No confirmed result/);
  assert.match(followupSettlement({...view, turns:[]},receipt), /No confirmed result/);
  view.turns[0].outcome = 'completed';
  assert.match(followupSettlement(view,receipt), /Turn 4 completed/);
  view.turns[0].needs_reconciliation = true;
  assert.match(followupSettlement(view,receipt), /Inspect Turn 4/);
  assert.equal(followupSettlement(view,{...receipt,queue:{state:'accepted'}}), null);
});
test('editing or moving a pending follow-up preserves Session inspection, never original-key Resume', () => {
  const saved = {session_id:'s', branch_id:'b'};
  const interrupted = snapshot({instance:'reopened', revision:9, saved, needs_reconciliation:true});
  const reviewed = {...interrupted, revision:10, needs_reconciliation:false};
  for (const revision of [1, 2, 3]) {
    const receipt = {...saved, queue:{state:'pending', revision, turn_id:null}};
    assert.deepEqual(followupInspectionTarget(interrupted, receipt),
      {expected_instance:'reopened', expected_revision:9, ...saved});
    assert.equal(followupResumeTarget(interrupted, receipt), null);
    assert.equal(followupInspectionTarget(reviewed, receipt), null);
    if (revision > 1) assert.equal(followupResumeTarget(reviewed, receipt), null);
  }
});
test('follow-up inspection requires a valid pending receipt on the visible idle branch', () => {
  const saved = {session_id:'s', branch_id:'b'};
  const view = snapshot({saved, needs_reconciliation:true});
  const queue = {state:'pending', revision:2, turn_id:null};
  const receipt = {...saved, queue};
  for (const changed of [{busy:true}, {pending:{run_id:2}}, {instance:''}, {revision:-1},
      {saved:null}, {saved:{...saved, branch_id:'other'}}, {saved:{...saved, session_id:'other'}}]) {
    assert.equal(followupInspectionTarget({...view, ...changed}, receipt), null);
  }
  for (const revision of [undefined, 0, -1, 1.5, '2', Number.MAX_SAFE_INTEGER + 1]) {
    assert.equal(followupInspectionTarget(view, {...receipt, queue:{...queue, revision}}), null);
  }
  for (const invalid of [null, {...queue, state:'claimed'}, {...queue, turn_id:4}]) {
    assert.equal(followupInspectionTarget(view, {...receipt, queue:invalid}), null);
  }
});
test('a stopped question permits explicit inspection without granting a new Input', () => {
  const saved = {session_id:'s', branch_id:'b'};
  const call = {call:{name:'ask_user', id:'q1', arguments:{wait_for:'user'}}, effect:'control', status:'interrupted'};
  const turn = {outcome:'cancelled', needs_reconciliation:true, tool_records:[call]};
  const view = snapshot({saved, turns:[turn], followup_queue:true, needs_reconciliation:true});
  assert.deepEqual(stoppedQuestionInspectionTarget(view), {expected_instance:'i', expected_revision:0, ...saved});
  for (const change of [{busy:true}, {followup_queue:false}, {needs_reconciliation:false}, {saved:null},
      {saved:{...saved, imported:true}}, {turns:[]}, {turns:[{...turn,tool_records:[]}]}]) {
    assert.equal(stoppedQuestionInspectionTarget({...view,...change}), null);
  }
  assert.equal(followupResumeTarget(view, null), null);
});
test('explicit Resume requires an unedited pending receipt on the visible idle branch', () => {
  const original = {session_id:'s', branch_id:'b'};
  const pending = {...original, queue:{state:'pending', revision:1, turn_id:null}};
  const view = snapshot({saved:original});
  assert.deepEqual(followupResumeTarget(view, pending), {expected_instance:'i', expected_revision:0});
  for (const changed of [{busy:true}, {pending:{run_id:2}}, {needs_reconciliation:true},
      {saved:null}, {saved:{...original,branch_id:'other'}}, {saved:{...original,session_id:'other'}}]) {
    assert.equal(followupResumeTarget({...view, ...changed}, pending), null);
  }
  for (const queue of [null, {state:'claimed',revision:1}, {state:'pending',revision:2}, {state:'pending',revision:1,turn_id:2}]) {
    assert.equal(followupResumeTarget(view, {...pending,queue}), null);
  }
});
test('send disabled for empty text', () => assert.equal(canSend(snapshot(),false,'  '),false));
test('UTF-8, not JS length, bounds prompts', () => { assert.equal(utf8Bytes('🐦'),4); assert.equal(canSend(snapshot(),false,'🐦'.repeat(MAX_PROMPT_BYTES/2)),false); });
test('normal Enter submits', () => assert.equal(isSubmitKey({key:'Enter',isComposing:false,shiftKey:false}),true));
test('Shift Enter inserts newline', () => assert.equal(isSubmitKey({key:'Enter',shiftKey:true}),false));
test('IME Enter does not submit', () => {assert.equal(isSubmitKey({key:'Enter',isComposing:true}),false);assert.equal(isSubmitKey({key:'Enter',keyCode:229}),false);});
test('stale snapshots do not roll back same owner', () => { const now=snapshot({sequence:8}); assert.equal(acceptSnapshot(now,snapshot({sequence:2})),now); });
test('new owner snapshot accepted', () => assert.equal(acceptSnapshot(snapshot({sequence:8}),snapshot({instance:'other'})).instance,'other'));
test('malformed snapshot rejected', () => assert.throws(() => acceptSnapshot(null,{})));
test('contiguous correct run delta appends', () => {const r=acceptDelta(snapshot({pending:{run_id:1,answer:'a'}}),1,{run_id:1,text:'b'});assert.equal(r.snapshot.pending.answer,'ab');assert.equal(r.applied,true);});
test('wrong run delta requires snapshot', () => assert.equal(acceptDelta(snapshot({pending:{run_id:1,answer:''}}),1,{run_id:2,text:'x'}).resync,true));
test('event gap requests snapshot', () => assert.equal(acceptDelta(snapshot({pending:{run_id:1,answer:''}}),2,{run_id:1,text:'x'}).resync,true));
test('duplicate delta ignored', () => assert.equal(acceptDelta(snapshot({sequence:4}),4,{run_id:1,text:'x'}).applied,false));
test('request binds exact revision and id', () => assert.deepEqual(submission(snapshot({revision:7}),'hello','same-id'),{request_id:'same-id',expected_revision:7,prompt:'hello'}));
test('submission cannot mutate the input snapshot', () => {const s=snapshot(); submission(s,'hi','id'); assert.equal(s.revision,0);assert.equal(s.turns.length,0);});

const accounts = [{id:'mine',allowed_models:['m1'],account_kind:'personal',inference_executor:'device'},{id:'team',allowed_models:['m2'],account_kind:'shared-server',inference_executor:'server'}];
test('account selection only includes allowed account and model',()=>{const s=snapshot({accounts});assert.deepEqual(submission(s,'hello','id',{account_id:'mine',model:'m1'}),{request_id:'id',expected_revision:0,prompt:'hello',account_id:'mine',model:'m1'});});
test('unlisted account cannot be silently used',()=>assert.throws(()=>submission(snapshot({accounts}),'hi','id',{account_id:'someone-else',model:'m1'})));
test('unlisted model cannot fall back',()=>assert.throws(()=>submission(snapshot({accounts}),'hi','id',{account_id:'mine',model:'other'})));
test('shared account must be explicitly selected',()=>{const body=submission(snapshot({accounts}),'hi','id',{account_id:'team',model:'m2'});assert.equal(body.account_id,'team');});
test('credential actor and billing fields are not copied from client choice',()=>{const body=submission(snapshot({accounts}),'hi','id',{account_id:'mine',model:'m1',api_key:'SENTINEL',actor:'other',payer:'victim',endpoint:'https://wrong.invalid'});assert.deepEqual(Object.keys(body).sort(),['account_id','expected_revision','model','prompt','request_id']);assert(!JSON.stringify(body).includes('SENTINEL'));});
test('uncertain mutation blocks send until explicit inspection acknowledgement',()=>assert.equal(canSend(snapshot({needs_reconciliation:true}),false,'continue'),false));
test('choices are inert metadata projections',()=>{const before=JSON.stringify(accounts);assert.equal(accountChoices(snapshot({accounts})).length,2);assert.equal(JSON.stringify(accounts),before);});
test('each tab keeps its own requested account choice',()=>{const shared=snapshot({accounts});const alice=submission(shared,'a','id-a',{account_id:'mine',model:'m1'});const bob=submission(shared,'b','id-b',{account_id:'team',model:'m2'});assert.equal(alice.account_id,'mine');assert.equal(bob.account_id,'team');assert.equal(shared.revision,0);});

test('account choice preserves only public payer metadata',()=>{const projected=accountChoices(snapshot({accounts:[{id:'team',allowed_models:['m'],payer:{kind:'shared',id:'project',api_key:'sentinel'},api_key:'sentinel'}]}));assert.deepEqual(projected[0].payer,{kind:'shared',id:'project'});assert(!JSON.stringify(projected).includes('sentinel'));});

const saved = (extra={}) => snapshot({saved:{session_id:'session-a',branch_id:'branch-a',head:'node-a',branch_revision:2},...extra});
test('saved submission binds exact branch and session without copying owner metadata',()=>{const s=saved();s.saved.api_key='NEVER_COPY';const b=submission(s,'hello','same');assert.equal(b.session_id,'session-a');assert.equal(b.branch_id,'branch-a');assert(!JSON.stringify(b).includes('NEVER_COPY'));});
test('malformed saved target is rejected on snapshot',()=>assert.throws(()=>acceptSnapshot(null,snapshot({saved:{session_id:'s'}}))));
test('same branch live revision does not retarget existing draft',()=>assert.equal(draftTargetChanged(saved(),saved({sequence:4,revision:8}),'draft'),false));
test('different saved branch requires draft retarget consent',()=>assert.equal(draftTargetChanged(saved(),saved({saved:{session_id:'session-a',branch_id:'branch-b',head:'node-b'}}),'draft'),true));
test('branch draft exchange is reversible and never evicts or overwrites another draft', () => {
  const left = { text: 'original', selection: [2, 4, 'backward'] };
  const right = { text: '', files: { media: [{ name: 'private.png' }], schema: null } };
  const full = new Map(Array.from({length: 16}, (_, i) => ['branch-' + i, right]));
  const next = exchangeDrafts(full, 'left', 'branch-0', left);
  assert.equal(next.incoming, right);
  assert.equal(next.drafts.get('left'), left);
  assert.equal(next.drafts.has('branch-0'), false);
  assert.equal(full.get('branch-0'), right); // The owner can still reject this switch.
  assert.equal(exchangeDrafts(next.drafts, 'branch-0', 'left', right).incoming, left);
  assert.throws(() => exchangeDrafts(full, 'left', null, left), /16 drafts/);
  assert.throws(() => exchangeDrafts(full, null, 'branch-0', left), /already has/);
  assert.throws(() => exchangeDrafts(full, 'branch-0', 'left', left), /other draft/);
  assert.throws(() => exchangeDrafts(new Map(), 'left', null, { text: 'é'.repeat(65537) }), /128 KiB/);
});
test('new owner with old draft requires explicit recovery',()=>assert.equal(draftTargetChanged(saved(),saved({instance:'new-owner'}),'draft'),true));
test('empty draft needs no retarget warning',()=>assert.equal(draftTargetChanged(saved(),saved({instance:'new-owner'}),'  '),false));
test('first authorized snapshot does not invent a previous draft target',()=>assert.equal(draftTargetChanged(null,saved(),'draft'),false));
test('settled persistent receipt is an existing result not a fresh stream',()=>assert.equal(submissionSettled({state:'settled'}),true));
test('recovered interrupted receipt is not replayed as a new model call',()=>assert.equal(submissionSettled({state:'interrupted'}),true));
test('accepted or absent receipt is not a completed run',()=>{assert.equal(submissionSettled({state:'accepted'}),false);assert.equal(submissionSettled(null),false);});

test('opaque receipt survives reload and an explicit retry binds the original target and implicit model', () => {
  const id = '00112233-4455-4677-8899-aabbccddeeff';
  assert.equal(restorePromptId({ getItem: () => id }), id);
  assert.equal(restorePromptId({ getItem: () => JSON.stringify({ prompt: 'private' }) }), null);
  assert.ok(confirmedPromptReceipt({ run_id: 12, revision: 3, state: 'interrupted' }));
  assert.equal(confirmedPromptReceipt({}), false);
  const original = saved({ identity: { actor: 'alice', account_id: 'mine', model: 'v1' } });
  const attempt = { instance: original.instance, identity: original.identity, body: submission(original, 'draft', id) };
  assert.ok(canRetryPrompt(original, attempt));
  for (const current of [
    { ...original, instance: 'replacement' }, { ...original, saved: null },
    { ...original, revision: 9 }, { ...original, pending: { run_id: 2 } },
    { ...original, identity: { ...original.identity, model: 'v2' } },
    { ...original, identity: { ...original.identity, actor: 'bob' } },
  ]) assert.equal(canRetryPrompt(current, attempt), false);
  assert.equal(canRetryPrompt(original, null), false);
});

test('authenticated actor label is a projection, never a request field', () => { const s=snapshot({identity:{actor:'internal:engineering:alice'}}); assert.equal(principalLabel(s),'internal:engineering:alice'); assert.equal(submission(s,'hi','req').actor,undefined); });
test('peer label cannot change requested account', () => {const s=snapshot({identity:{actor:'internal:engineering:bob'},accounts}); const p=submission(s,'hello','req',{account_id:'team',model:'m2'});assert.equal(principalLabel(s),'internal:engineering:bob');assert.equal(p.account_id,'team');assert.equal(p.payer,undefined);});
test('malformed labels have a safe display fallback',()=>{for(const actor of ['<script>','a\nb','', 'a'.repeat(129),null])assert.equal(principalLabel(snapshot({identity:{actor}})),'Authenticated participant');});
test('no snapshot does not invent a Unix actor',()=>assert.equal(principalLabel(null),'Authenticated participant'));

test('tool labels retain authored parent identity without exposing arguments or output', () => {
  const call = { id: 'child-1', name: 'read', arguments: { path: 'private.txt' } };
  assert.equal(toolRecordLabel({ call }), 'read');
  const record = {
    authored_call_v1: { call, origin: { parent_call_id: 'parent-1', source: { kind: 'host', id: 'trusted-host', epoch: 1 } } },
    status: 'succeeded', output: { content: 'private receipt' },
  };
  assert.equal(toolRecordLabel(record), 'read · authored child of parent-1');
  assert.equal(toolRecordLabel({ ...record, call }), 'unknown authored tool');
  assert.equal(toolRecordLabel({ authored_call_v1: { call } }), 'unknown authored tool');
  assert.equal(toolRecordLabel(null), 'tool');
});
