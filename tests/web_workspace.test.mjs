import test from 'node:test';import assert from 'node:assert/strict';
import {initialLayout,reduceLayout,validateLayout,groupRects,changeRows,sessionTarget,sessionMetrics,KINDS} from '../web/workspace-model.js';
import { reviewFileSource } from '../web/src/file-excerpt.js';
import { activityRows, editFragments, eventKey, gitFileItems, observedCall } from '../web/src/file-activity.js';
import { createWorkspaceViews, documentLabels, inspectionLabels, normalizeWorkspaceTargets, checkedWorkspaceSequence, WORKSPACE_VIEW_LIMITS } from '../web/src/workspace-views.js';
import { createDocumentDocking, takeDocumentDockTicket } from '../web/src/document-docking.js';
import { branchIndex, branchKey, branchRows, currentBranch, forkTree, machineBranches, matchingSessions, matchingViewIds, resultPage, sessionFamily, sessionTree } from '../web/src/session-catalog.js';

test('machine search keeps duplicate labels separate and distinguishes missing access from no matches', () => {
  const descriptor = { id: 'a', kind: 'machine', label: 'Build', files: false, git: false, agents: true, expires_at: 8000 };
  const [a, b] = normalizeWorkspaceTargets([descriptor, { ...descriptor, id: 'b' }]);
  assert.deepEqual([a.label, b.label], ['#1 · Build', '#2 · Build']);
  assert.throws(() => normalizeWorkspaceTargets([descriptor, descriptor]), /Duplicate/);
  const main = { title: 'Notes', branch_name: 'main' };
  const fork = { title: 'Notes', branch_name: 'fork' };
  const page = { route: { target_id: 'a' }, targets: [main, fork], expiresAt: 7 };
  assert.deepEqual(machineBranches(page, a, ' build NOTES Fork ', 6), [fork]);
  assert.deepEqual(machineBranches(page, a, 'main fork', 6), []);
  assert.equal(machineBranches(page, b, '', 6), null);
  assert.equal(machineBranches(page, { ...a, agents: false }, '', 6), null);
  assert.equal(machineBranches(page, a, '', 7), null);
  assert.equal(machineBranches({ ...page, expiresAt: 9 }, a, '', 8), null);
});

test('session search exposes exact forks without matching, watching or activating by name', () => {
  const source = { store_id: 'store', source_epoch: 'owner' };
  const main = { id: 'original', name: 'feature-id' };
  const fork = { id: 'feature-id', name: 'Feature' };
  const session = { id: 's', title: 'Notes', directory: '/Work', branches: [main, fork] };
  const saved = { session_id: 's', branch_id: main.id, branch_name: main.name };
  assert.deepEqual(matchingSessions([session], ' ID ')[0].branches, [main]);
  assert.deepEqual(matchingSessions([session], '/work')[0].branches, [main, fork]);
  assert.deepEqual(matchingSessions([session], ' work  ID NOTES ')[0].branches, [main]);
  assert.deepEqual(matchingSessions([{ ...session, branches: [main, { name: 'other' }] }], 'other id'), []);
  assert.equal(currentBranch(saved, session, fork), false);
  const watch = branchKey(source, session, fork);
  assert.equal(branchKey(source, session, { ...fork, name: 'renamed' }), watch);
  assert.notEqual(branchKey(source, session, { ...fork, id: 'replacement' }), watch);
  assert.notEqual(branchKey({ ...source, source_epoch: 'another' }, session, fork), watch);
  assert.notEqual(branchKey(source, { ...session, shared: true }, fork), watch);
});

test('automation is opt-in; exact delegation and fork edges survive filtering without inventing parents', () => {
  const branches = [{ id: 'fork', name: 'review' }, { id: 'root', name: 'main' }];
  const parent = { id: 'p', title: '#automation', branches, fork_parents: { fork: 'root' } };
  const child = { id: 'c', title: 'Build', parent: { session_id: 'p', branch_id: 'fork' }, branches };
  const grandchild = { ...child, id: 'g', parent: { session_id: 'c' } };
  const run = { ...parent, id: 'scheduled', automation: true };
  const sessions = [grandchild, run, child, parent];
  assert.deepEqual(sessionTree(sessions, '').map(s => [s.id, s.ancestors]), [['p', []], ['c', ['p']], ['g', ['p', 'c']]]);
  assert.deepEqual(sessionTree(sessions, 'Build')[0].ancestors, []);
  assert.deepEqual(forkTree(parent).map(b => b.ancestors), [[], ['root']]);

  assert.deepEqual(matchingSessions(sessions, ' #Automation REVIEW ')[0].branches, [branches[0]]);
  assert.deepEqual(matchingSessions(sessions, '', 'history'), [run]);
  assert.deepEqual(matchingSessions(sessions, '', 'watch'), sessions);
  assert.deepEqual(matchingSessions(sessions, 'automation'), [parent]);
  assert.equal(sessionTree([{ ...parent, parent: { session_id: 'c' } }, child], '').length, 2);
});

test('family activity follows exact delegation branches without guessing sibling forks or crossing an invisible parent', () => {
  const branches = [{ id: 'main' }, { id: 'fork' }];
  const member = (id, session_id, branch_id = 'fork') => ({
    id, branches, parent: session_id && { session_id, branch_id },
  });
  const root = member('p'), child = member('c', 'p'), peer = member('peer', 'p');
  const grandchild = member('g', 'c', 'main'), other = member('other', 'p', 'main');
  const catalog = [grandchild, child, peer, root, other];
  const family = (session_id, branch_id, sessions = catalog) =>
    sessionFamily(sessions, { session_id, branch_id }).map(row =>
      [row.session.id, row.branch.id, row.relation, row.descendant, row.via?.branch.id]);
  assert.deepEqual(family('c', 'main'), [
    ['p', 'fork', 'Parent', false, undefined],
    ['g', 'main', 'Child', true, 'main'], ['g', 'fork', 'Child', true, 'main'],
    ['peer', 'main', 'Sibling', false, 'fork'], ['peer', 'fork', 'Sibling', false, 'fork'],
  ]);
  assert.deepEqual(family('g', 'main').slice(0, 2).map(row => row[2]), ['Ancestor', 'Parent']);
  assert.equal(family('p', 'fork').filter(row => row[2] === 'Descendant').length, 2);
  assert.equal(family('c', 'fork').some(row => row[3]), false);
  assert.deepEqual(family('g', 'main', [root, { ...child, shared: true }, grandchild]), []);
  assert.deepEqual(family('g', 'main', [root, { ...child, branches: [branches[1]] }, grandchild]), []);
  assert.deepEqual(family('c', 'main', [member('p', 'c'), child]), []);
});

test('open view search keeps same-named branches distinct and excludes expired pins', () => {
  const snapshot = { title: 'Notes', branch_name: 'Review' };
  const pins = [{ id: 'a', snapshot }, { id: 'b', snapshot, remoteTargetId: 'peer' }, { id: 'c', snapshot: null }];
  const machine = view => view.remoteTargetId ? 'Remote · Atlas' : 'Local';
  assert.deepEqual(matchingViewIds(pins, ' ATLas ', machine), ['b']);
  assert.deepEqual(matchingViewIds(pins, 'review', machine), ['a', 'b']);
  assert.deepEqual(matchingViewIds(pins, 'review Notes atlas', machine), ['b']);
  assert.deepEqual(matchingViewIds(pins, '', machine), ['a', 'b']);
});

test('inspection tabs distinguish matching folders, copies and expired peers without borrowing another catalog', () => {
  const source = { store_id: 'store', source_epoch: 'owner' };
  const sessions = ['api', 'ui', 'api'].map((name, i) => ({
    id: String(i), directory: '/work/' + name + '/src', branches: [{ id: 'main' }],
  }));
  const pins = sessions.map(({ id }) => ({ id, snapshot: {
    ...source, session_id: id, branch_id: 'main', title: 'Notes', branch_name: 'Review',
  } }));
  const machine = view => view.remote ? 'Remote · Atlas' : view.delegated ? 'Delegated' : 'Local';
  const labels = inspectionLabels(pins, machine, source, sessions);
  assert.deepEqual([...labels.values()].map(row => row.hint), ['#1 · api/src', 'ui/src', '#2 · api/src']);
  assert.deepEqual(matchingViewIds(pins, 'local UI/SRC notes', machine, labels), ['1']);
  const single = inspectionLabels([pins[0], { ...pins[1], snapshot: null }], machine, source, sessions);
  assert.deepEqual([...single.values()], [{ title: 'View: Notes · Review', hint: '', detail: '/work/api/src' }]);

  const pin = pins[0];
  const others = [{ ...pin, remote: true }, { ...pin, delegated: true },
    ...[{ store_id: 'other' }, { source_epoch: 'new' }, { branch_id: 'other' }].map(patch =>
      ({ ...pin, snapshot: { ...pin.snapshot, ...patch } }))];
  for (const view of others) {
    assert.equal(inspectionLabels([view], machine, source, sessions).get(view.id).detail, '');
  }
  assert.equal(inspectionLabels([pin], machine, source, [{ ...sessions[0], shared: true }]).get(pin.id).detail, '');
});

test('paging across same-name forks retains exact targets and clamps after catalog shrink', () => {
  const branches = Array.from({ length: 61 }, (_, i) => ({ id: String(i), name: 'main' }));
  const sessions = ['first', 'second'].map(id => ({ id, title: 'Notes', directory: '/' + id, branches }));
  const rows = branchRows(matchingSessions(sessions, 'notes main'));
  const page = resultPage(rows, 1, 60);
  assert.equal(page.total, 122);
  assert.equal(page.rows.length, 60);
  assert.deepEqual(page.rows[0], { session: sessions[0], branch: branches[60] });
  assert.deepEqual(page.rows[1], { session: sessions[1], branch: branches[0] });
  const reordered = [sessions[1], sessions[0]];
  assert.equal(branchIndex(reordered, 'first', '60', true), 1);
  assert.equal(branchIndex(reordered, 'first', '60', false), 121);
  assert.equal(branchIndex([sessions[1]], 'first', '60', false), -1);
  const tail = resultPage(branchRows(matchingSessions(sessions, 'second')), 2, 60);
  assert.equal(tail.index, 1);
  assert.deepEqual(tail.rows, [{ session: sessions[1], branch: branches[60] }]);
});

const open=(s,kind,resource)=>reduceLayout(s,{type:'open',target:{kind,title:kind,resource}});
test('one conversation without network dependencies',()=>{const s=initialLayout();assert.equal(Object.keys(s.views).length,1);assert.equal(s.views.v1.kind,'conversation');});
for(const kind of KINDS)test(`group accepts ${kind}`,()=>{const s=open(initialLayout(),kind,kind);validateLayout(s);assert(Object.values(s.views).some(v=>v.kind===kind));});
test('moving keeps view target and identity',()=>{let s=open(initialLayout(),'terminal','pty-a');const v=s.groups.g1.active;s=reduceLayout(s,{type:'split'});s=reduceLayout(s,{type:'move',view:v});assert.equal(s.groups[s.focused].active,v);assert.equal(s.views[v].resource,'pty-a');});
test('invalid move preserves input',()=>{const s=initialLayout(),copy=JSON.stringify(s);assert.throws(()=>reduceLayout(s,{type:'move',view:'fake'}));assert.equal(JSON.stringify(s),copy);});
test('view reopening does not duplicate underlying resource',()=>{let s=open(initialLayout(),'terminal','pty');s=reduceLayout(s,{type:'split'});s=open(s,'terminal','pty');assert.equal(Object.values(s.views).filter(v=>v.kind==='terminal').length,1);});
test('explicit duplicate has separate view same resource',()=>{let s=open(initialLayout(),'terminal','pty');s=reduceLayout(s,{type:'open',target:{kind:'terminal',title:'terminal',resource:'pty'},duplicate:true});assert.equal(Object.values(s.views).filter(v=>v.kind==='terminal').length,2);});
test('close group moves tabs not destroys resources',()=>{let s=reduceLayout(initialLayout(),{type:'split'});s=open(s,'site','site-a');const id=s.groups[s.focused].active;s=reduceLayout(s,{type:'close_group'});assert.equal(s.views[id].resource,'site-a');assert.equal(Object.keys(s.groups).length,1);});
test('last group cannot close',()=>assert.throws(()=>reduceLayout(initialLayout(),{type:'close_group'})));
test('small viewport retains desired split',()=>{const s=reduceLayout(initialLayout(),{type:'split'}),before=JSON.stringify(s);assert.equal(groupRects(s,400,300).collapsed,true);assert.equal(JSON.stringify(s),before);assert.equal(Object.keys(groupRects(s,1200,600).groups).length,2);});
test('navigation not a fourth worktree family',()=>assert.throws(()=>reduceLayout(initialLayout(),{type:'navigator',kind:'worktrees'})));
test('all left or right is view geometry only',()=>{let s=reduceLayout(initialLayout(),{type:'side',side:'right'});assert.equal(s.side,'right');assert.equal(s.views.v1.kind,'conversation');});
test('same file in staged and unstaged stays separate',()=>{const rows=changeRows([{id:'1',group:'Staged',path:'src/a',label:'src/a'},{id:'2',group:'Unstaged',path:'src/a',label:'src/a'}],true);assert.equal(rows.filter(v=>v.kind==='item').length,2);});
test('fold affects only its change group',()=>{const rows=changeRows([{id:'1',group:'Staged',path:'src/a',label:'src/a'},{id:'2',group:'Unstaged',path:'src/a',label:'src/a'}],true,'',new Set(['Staged/src']));assert.deepEqual(rows.filter(v=>v.kind==='item').map(v=>v.id),['2']);});
test('filter leaves no empty invented groups',()=>assert.equal(changeRows([{group:'Staged',path:'a'}],false,'z').length,0));
test('no hidden context on model or tab switch',()=>{const s={instance:'i',saved:{session_id:'s',branch_id:'b'}};assert.equal(sessionTarget(s),sessionTarget({...s,model:'other'}));assert.notEqual(sessionTarget(s),sessionTarget({...s,instance:'new'}));});
test('metrics are observed counts not cost estimates',()=>{const m=sessionMetrics({turns:[{outcome:'completed',invocations:[{}]},{outcome:'failed'}],pending:{}});assert.equal(m.completed,1);assert.equal(m.active,1);assert.equal(m.observed_invocations,1);assert.equal(m.dollars,undefined);});
test('limit groups',()=>{let s=initialLayout();for(let i=0;i<3;i++)s=reduceLayout(s,{type:'split'});assert.throws(()=>reduceLayout(s,{type:'split'}));});
test('forged descriptor is not supported',()=>assert.throws(()=>open(initialLayout(),'raw-script','x')));
test('invalid ratios rejected',()=>{const s=initialLayout();s.root={axis:'columns',ratio:NaN,first:{group:'g1'},second:{group:'g1'}};assert.throws(()=>validateLayout(s));});
test('reorder and selection are independent',()=>{let s=open(initialLayout(),'logs','logs');const active=s.groups.g1.active;s=reduceLayout(s,{type:'reorder',view:active,index:0});assert.equal(s.groups.g1.tabs[0],active);assert.equal(s.groups.g1.active,active);});
test('finite view cap',()=>{let s=initialLayout();for(let i=0;i<23;i++)s=open(s,'file',String(i));assert.throws(()=>open(s,'file','overflow'));});

// Shipping Solid controller. The historical reducer cases above remain intact.
const wsSource = (source_id = 'surface-owner') => ({ source_id, view_root: { id: 'launch-scope', label: '/fixture/launch' } });
function wsFixture(clocks = {}) {
  const calls = [], events = [];
  let external = 1;
  let subscriber = () => {};
  const state = createWorkspaceViews({ ...clocks, externalDocumentCount: () => external, onChange: event => { events.push(event); subscriber(event); },
    request(body, options) {
      let resolve, reject;
      const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
      calls.push({ body, ...options, resolve, reject });
      return promise;
    } });
  state.setSource(wsSource());
  return { state, calls, events, external(value) { external = value; }, observe(value) { subscriber = value; } };
}
const wsReply = (call, result) => ({ source_id: call.body.source_id, scope_id: call.body.scope_id, result });
const wsFile = (call, value = 'file text 雪') => ({ context: call.body.scope_id, path: call.body.request.path, text: value, read_only: true });
const wsList = call => ({ context: call.body.scope_id, path: call.body.request.path, entries: [
  { name: 'lib.rs', path: 'src/lib.rs', kind: 'file' },
], incomplete: false });
const wsReview = (review_id = 'review-original', patch = {}) => ({ kind: 'review', id: review_id,
  root: '/fixture/launch', path: 'src/lib.rs', basis: 'immutable original',
  lines: [{ kind: 'context', text: 'original review 雪' }], binary: false, truncated: false,
  same_agent_root: true, read_only: true, ...patch });
const commitDetails = {
  author: { name: 'Writer', email: 'writer@example.invalid', timestamp: 1700000000, offset: '-0330' },
  committer: { name: 'Editor', email: 'editor@example.invalid', timestamp: 1700000400, offset: '+0545' },
  message: 'Subject\n\nBody with <markup> 雪\n',
};

test('commit tabs keep their own exact scope and pin; denied scope scrubs trees and blobs', async () => {
  const { state, calls } = wsFixture(), local = { ...wsSource(), git_snapshots: true, files: true, draft_scope: 'launch-scope' };
  state.setSource(local);
  const git = state.openContainer('git');
  state.patchNavigator(git, { mode: 'branches' });
  const tip = 'a'.repeat(40), previous = 'b'.repeat(40);
  const answer = result => { const call = calls.at(-1); call.resolve(wsReply(call, result)); };
  const snapshot = { kind: 'snapshot', snapshot_id: 'first', tip, commit: tip, recent: [[tip, 'Subject']],
    reference: 'HEAD', root: '/fixture/launch', read_only: true };
  const tree = { kind: 'tree', snapshot_id: 'first', commit: tip, path: '', incomplete: false,
    entries: [{ name: 'x', path: 'x', kind: 'file' }], moved: false };
  const opening = state.openSnapshot(git, 'head');
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_head' });
  answer(snapshot);
  const first = await opening;
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_tree', snapshot_id: 'first', path: '' });
  answer(tree);
  await new Promise(resolve => setImmediate(resolve));
  const blob = { kind: 'blob', snapshot_id: 'first', commit: tip, path: 'x', text: 'pinned', read_only: true };
  const mismatched = state.readSnapshot(first, 'blob', 'x');
  answer({ ...blob, commit: previous });
  assert.equal(await mismatched, null);
  assert.equal(state.getDocument(first).blob, null);
  const descent = state.readSnapshot(first, 'tree', 'src');
  const stale = calls.at(-1);
  const reading = state.readSnapshot(first, 'blob', 'x');
  assert.equal(stale.signal.aborted, true);
  stale.resolve(wsReply(stale, { ...tree, path: 'src', entries: [] }));
  assert.equal(await descent, null);
  answer(blob);
  await reading;
  assert.equal(state.canStartHere(local, null, first), false);
  assert.throws(() => state.pinDocument(first, () => {}, 'pin'));
  assert.throws(() => state.moveDocument(first, git));
  assert.equal(state.revealTarget(first), null);
  await assert.rejects(state.openSnapshot(first, 'HEAD~2'), /snapshot target/);
  const page = { kind: 'history', snapshot_id: 'first', commit: tip, path: 'x', page: 0, more: true,
    entries: [{ commit: previous, subject: 'Earlier change', date: '2026-12-23', status: 'M' }] };
  const wrong = state.snapshotHistory(first);
  answer({ ...page, commit: previous });
  assert.equal(await wrong, null);
  assert.equal(state.getDocument(first).history, null);
  const history = state.snapshotHistory(first);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_history', snapshot_id: 'first', path: 'x', page: 0 });
  answer(page);
  await history;
  assert.deepEqual(state.comparisonChoices(first), [[previous, 'Earlier change']]);
  const parent = 'c'.repeat(40);
  const change = { kind: 'change', snapshot_id: 'first', path: 'x', commit: previous, parent, merge: false,
    before: { text: 'parent', executable: false }, after: { text: '', executable: false }, read_only: true };
  assert.equal(state.compareSnapshot(first, 'change', parent), false);
  const invalid = state.compareSnapshot(first, 'change', previous);
  answer({ ...change, parent: null, before: null });
  assert.equal(await invalid, null); // a modification must have both sides
  assert.equal(state.getDocument(first).compared, null);
  const selected = state.compareSnapshot(first, 'change', previous);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_change', snapshot_id: 'first', commit: previous, path: 'x' });
  answer(change);
  assert.deepEqual(await selected, change);
  assert.equal(state.getDocument(first).compared.before.text, 'parent');
  assert.equal(state.getDocument(first).blob.text, 'pinned');
  const overview = { kind: 'overview', snapshot_id: 'first', commit: previous, parent, merge: false, details: commitDetails,
    page: 0, page_size: 100, total: 3, read_only: true, entries: [
      { path: 'x', status: 'M' }, { path: 'gone', status: 'D' }, { path: null, label: 'link', status: 'A' }] };
  assert.equal(state.snapshotOverview(first, parent), false);
  const mismatchedPage = state.snapshotOverview(first, previous);
  answer({ ...overview, commit: tip });
  assert.equal(await mismatchedPage, null);
  const invalidTime = state.snapshotOverview(first, previous);
  answer({ ...overview, details: { ...commitDetails, author: { ...commitDetails.author, offset: '+0460' } } });
  assert.equal(await invalidTime, null);
  const listing = state.snapshotOverview(first, previous);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_overview', snapshot_id: 'first', commit: previous, page: 0 });
  answer(overview);
  await listing;
  assert.deepEqual(state.getDocument(first).overview.details, commitDetails);
  assert.equal(state.snapshotOverviewFile(first, 'link'), false);
  assert.equal(state.snapshotOverviewFile(first, 'not listed'), false);
  const deletion = { ...change, path: 'gone', after: null };
  const wrongParent = state.snapshotOverviewFile(first, 'gone');
  answer({ ...deletion, parent: tip });
  assert.equal(await wrongParent, null);
  const openGone = state.snapshotOverviewFile(first, 'gone');
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_change', snapshot_id: 'first', commit: previous, path: 'gone' });
  answer(deletion);
  await openGone;
  assert.deepEqual(state.getDocument(first).overviewDiff, deletion);
  const departed = state.snapshotOverviewFile(first, 'x'), delayed = calls.at(-1);
  state.snapshotOverview(first, null);
  assert.ok(delayed.signal.aborted);
  delayed.resolve(wsReply(delayed, change));
  assert.equal(await departed, null);
  assert.equal(state.getDocument(first).overviewDiff, null);
  assert.equal(state.getDocument(first).overview, null);
  assert.deepEqual(state.getDocument(first).compared, change);
  const late = state.compareSnapshot(first, 'change', previous), pending = calls.at(-1);
  assert.equal(state.snapshotHistory(first), true);
  assert.ok(pending.signal.aborted);
  pending.resolve(wsReply(pending, change));
  assert.equal(await late, null);
  assert.equal(state.getDocument(first).compared, null);
  assert.deepEqual(state.getDocument(first).history, page);
  const earlier = state.openSnapshot(first, previous);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_commit', snapshot_id: 'first', commit: previous });
  answer({ ...snapshot, snapshot_id: 'second', commit: previous });
  const second = await earlier;
  assert.notEqual(second, first);
  assert.equal(state.getDocument(second).target.commit, previous);
  assert.equal(state.getDocument(first).blob.text, 'pinned');
  assert.deepEqual(state.getDocument(first).tree, tree);
  assert.deepEqual(state.comparisonChoices(first), [[previous, 'Open · HEAD']]);
  const peerRead = state.compareSnapshot(first, 'commit', previous);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_blob', snapshot_id: 'second', path: 'x' });
  answer({ ...blob, snapshot_id: 'second', commit: previous, text: 'older' });
  await peerRead;
  assert.equal(state.getDocument(first).compared.text, 'older');
  assert.equal(state.getDocument(first).target.commit, tip);
  const comparing = state.compareSnapshot(first);
  const live = calls.at(-1);
  assert.deepEqual(live.body, { op: 'view', source_id: local.source_id, scope_id: local.draft_scope,
    request: { op: 'file', path: 'x' } });
  answer(wsFile(live, ''));
  await comparing;
  assert.equal(state.getDocument(first).compared.text, '');
  assert.equal(state.getDocument(first).blob.text, 'pinned');
  assert.equal(state.getDocument(second).compared, null);
  const call = calls.find(call => call.body.request.snapshot_id === 'second');
  call.reject(Object.assign(new Error('scope lost'), { status: 403, code: 'scope_denied',
    source_id: local.source_id, scope_id: local.draft_scope }));
  await new Promise(resolve => setImmediate(resolve));
  for (const id of [first, second]) {
    const doc = state.getDocument(id);
    assert.ok(doc.unavailable && !doc.data && !doc.tree && !doc.blob && !doc.compared && !doc.history && !doc.fileView);
  }
});

function snapshotFixture() {
  const { state, calls } = wsFixture();
  state.setSource({ ...wsSource(), git_snapshots: true });
  const git = state.openContainer('git');
  state.patchNavigator(git, { mode: 'branches' });
  const answer = result => { const call = calls.at(-1); call.resolve(wsReply(call, result)); };
  async function pin(snapshot_id, commit) {
    const opening = state.openSnapshot(git, 'head');
    answer({ kind: 'snapshot', snapshot_id, commit, tip: commit, recent: null, reference: 'HEAD',
      root: '/fixture/launch', read_only: true });
    const id = await opening;
    answer({ kind: 'tree', snapshot_id, commit, path: '', entries: [], moved: false, incomplete: false });
    await new Promise(resolve => setImmediate(resolve));
    return id;
  }
  return { state, calls, answer, pin };
}

test('pinned file search keeps the folder and preview, rejects mismatched pages and cancels on clear', async () => {
  const { state, calls, answer, pin } = snapshotFixture();
  const commit = 'a'.repeat(40), id = await pin('pin', commit);
  const folder = state.getDocument(id).tree;
  const find = (query, page = 0) => state.snapshotFileSearch(id, query, page);
  const paths = ['src/a/file.rs', 'src/b/file.rs'];
  const result = { kind: 'file_search', snapshot_id: 'pin', commit, query: 'FILE.rs', page: 0,
    paths, incomplete: false, more: false };
  assert.throws(() => find('雪'.repeat(86)), /query/);
  for (const mismatch of [{ query: 'old' }, { commit: 'b'.repeat(40) }, { page: 1 }, { paths: ['../file.rs'] }]) {
    const read = find('FILE.rs');
    answer({ ...result, ...mismatch });
    assert.equal(await read, null);
    assert.equal(state.getDocument(id).fileMatches, null);
  }
  const first = find('old'), stale = calls.at(-1);
  const current = find('FILE.rs');
  assert.ok(stale.signal.aborted);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_file_search', snapshot_id: 'pin', query: 'FILE.rs', page: 0 });
  answer(result);
  assert.deepEqual(await current, result);
  stale.resolve(wsReply(stale, { ...result, query: 'old', paths: [] }));
  assert.equal(await first, null);
  const open = state.readSnapshot(id, 'blob', paths[1]);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_blob', snapshot_id: 'pin', path: paths[1] });
  answer({ kind: 'blob', snapshot_id: 'pin', commit, path: paths[1], text: 'historical', read_only: true });
  await open;
  assert.deepEqual(state.getDocument(id).fileMatches, result);
  const late = find('other'), pending = calls.at(-1);
  assert.equal(state.getDocument(id).fileMatches, null);
  assert.equal(find(''), true);
  assert.ok(pending.signal.aborted);
  pending.resolve(wsReply(pending, { ...result, query: 'other', paths: [] }));
  assert.equal(await late, null);
  const restored = state.getDocument(id);
  assert.equal(restored.fileMatches, null);
  assert.equal(restored.fileQuery, '');
  assert.equal(restored.tree, folder);
  assert.equal(restored.blob.text, 'historical');
});

test('branch pages stay on their pin through overviews, peer tabs and late reads', async () => {
  const { state, calls, answer, pin } = snapshotFixture();
  const commit = 'a'.repeat(40), older = 'b'.repeat(40);
  const id = await pin('branch', commit);
  const page = { kind: 'commits', snapshot_id: 'branch', commit, page: 1, more: false,
    entries: [{ commit: older, date: '2026-12-24', subject: 'Older revision' }] };
  const wrong = state.snapshotCommits(id, 1);
  answer({ ...page, commit: older });
  assert.equal(await wrong, null);
  const reading = state.snapshotCommits(id, 1);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_commits', snapshot_id: 'branch', page: 1 });
  answer(page);
  await reading;
  const opening = state.snapshotOverview(id, older);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_overview', snapshot_id: 'branch', commit: older, page: 0 });
  answer({ kind: 'overview', snapshot_id: 'branch', commit: older, page: 0, parent: null, merge: false,
    details: commitDetails,
    read_only: true, total: 0, page_size: 100, entries: [] });
  const overview = await opening;
  const browse = state.openSnapshot(id, overview.commit);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_commit', snapshot_id: 'branch', commit: older });
  const snapshot = { kind: 'snapshot', snapshot_id: 'peer', commit: older, tip: commit, recent: null,
    reference: 'HEAD', root: '/fixture/launch', read_only: true };
  answer(snapshot);
  const peer = await browse;
  assert.notEqual(peer, id);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_tree', snapshot_id: 'peer', path: '' });
  answer({ kind: 'tree', snapshot_id: 'peer', commit: older, path: '', entries: [], moved: true, incomplete: false });
  assert.equal(state.getDocument(peer).target.commit, older);
  assert.equal(state.getDocument(id).overview, overview);
  const leaving = state.openSnapshot(id, older), delayed = calls.at(-1);
  state.snapshotOverview(id, null);
  assert.ok(delayed.signal.aborted);
  delayed.resolve(wsReply(delayed, { ...snapshot, snapshot_id: 'late' }));
  assert.equal(await leaving, null);
  assert.equal(state.listDocuments().length, 2);
  assert.deepEqual(state.getDocument(id).commits, page);
  const comparing = state.compareRevisions(id, older, commit);
  const pair = calls.at(-1);
  assert.deepEqual(pair.body.request.base, { snapshot_id: 'branch', commit: older });
  state.snapshotOverview(id, null);
  pair.resolve(null);
  assert.equal(await comparing, null);
  const late = state.snapshotCommits(id, 0), pending = calls.at(-1);
  state.snapshotCommits(id, null);
  assert.ok(pending.signal.aborted);
  pending.resolve(wsReply(pending, { ...page, page: 0, entries: [{ ...page.entries[0], commit }] }));
  assert.equal(await late, null);
  assert.equal(state.getDocument(id).commits, null);
  assert.equal(state.getDocument(id).commitPage, null);
  assert.equal(state.getDocument(id).target.commit, commit);
});

test('commit searches bind page replies to the applied query and discard superseded results', async () => {
  const { state, calls, answer, pin } = snapshotFixture();
  const commit = 'a'.repeat(40), older = 'b'.repeat(40);
  const id = await pin('branch', commit);
  const page = { kind: 'commits', snapshot_id: 'branch', commit, page: 0, query: 'price', more: false,
    entries: [{ commit: older, date: '2026-12-24', subject: 'Price fix' }] };
  assert.throws(() => state.snapshotCommits(id, 0, '雪'.repeat(86)), /query/);
  const first = state.snapshotCommits(id, 0, 'price');
  answer(page);
  assert.deepEqual(await first, page);
  const next = state.snapshotCommits(id, 1), late = calls.at(-1);
  assert.equal(state.getDocument(id).readingCommits, true);
  assert.deepEqual(late.body.request, { op: 'snapshot_commits', snapshot_id: 'branch', page: 1, query: 'price' });
  const changed = state.snapshotCommits(id, 0, 'tax');
  assert.equal(state.getDocument(id).commits, null);
  assert.ok(late.signal.aborted);
  late.resolve(wsReply(late, { ...page, page: 1 }));
  answer(page);
  assert.equal(await next, null);
  assert.equal(await changed, null);
  assert.equal(state.getDocument(id).readingCommits, false);
  assert.equal(state.getDocument(id).commits, null);
  const retry = state.snapshotCommits(id);
  assert.equal(calls.at(-1).body.request.query, 'tax');
  answer({ ...page, query: 'tax', entries: [] });
  assert.deepEqual((await retry).entries, []);
  const cleared = state.snapshotCommits(id, 0, '');
  assert.equal(Object.hasOwn(calls.at(-1).body.request, 'query'), false);
  answer({ ...page, query: undefined });
  assert.equal(await cleared, null); // Unfiltered page zero must still begin at the pin.
  state.snapshotCommits(id, null);
  assert.equal(state.getDocument(id).commitQuery, '');
});

test('repository comparisons bind both revisions across page, file and peer-tab changes', async () => {
  const { state, calls, answer, pin } = snapshotFixture();
  const from = 'a'.repeat(40), to = 'b'.repeat(40);
  const id = await pin('start', from), peer = await pin('end', to);
  const target = { snapshot_id: 'end', commit: to, base: { snapshot_id: 'start', commit: from } };
  const page = { kind: 'overview', ...target, read_only: true, page: 0, total: 2, page_size: 1,
    entries: [{ status: 'A', path: 'added' }] };
  assert.equal(state.compareRevisions(id, from, from), false);
  assert.equal(state.compareRevisions(id, 'HEAD', to), false);
  const wrong = state.compareRevisions(id, from, to);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_overview', ...target, page: 0 });
  answer({ ...page, base: { ...target.base, snapshot_id: 'unrelated' } });
  assert.equal(await wrong, null);
  const mixed = state.snapshotOverviewPage(id, 0);
  answer({ ...page, details: commitDetails });
  assert.equal(await mixed, null);
  const retry = state.snapshotOverviewPage(id, 0);
  answer(page);
  await retry;
  state.closeDocument(peer);
  const next = state.snapshotOverviewPage(id, 1);
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_overview', ...target, page: 1 });
  answer({ ...page, page: 1, entries: [{ status: 'D', path: 'removed' }] });
  await next;
  assert.equal(state.snapshotOverviewFile(id, 'added'), false);
  const change = { kind: 'change', ...target, path: 'removed', read_only: true,
    before: { text: 'before', executable: false }, after: null };
  const mismatched = state.snapshotOverviewFile(id, 'removed');
  assert.deepEqual(calls.at(-1).body.request, { op: 'snapshot_change', ...target, path: 'removed' });
  answer({ ...change, base: undefined, parent: from, merge: false });
  assert.equal(await mismatched, null);
  const reading = state.snapshotOverviewFile(id, 'removed');
  answer(change);
  assert.deepEqual(await reading, change);
  assert.equal(state.getDocument(id).target.commit, from);
  state.snapshotOverview(id, null);
  assert.equal(state.getDocument(id).overviewTarget, null);
  assert.equal(state.getDocument(id).overviewDiff, null);
});

test('file comparisons cannot follow a path switch, invent missing text or borrow another checkout', async () => {
  const { state, calls } = wsFixture();
  state.setSource({ ...wsSource(), git_snapshots: true, files: true });
  const git = state.openContainer('git'), commit = 'c'.repeat(40);
  const answer = result => { const call = calls.at(-1); call.resolve(wsReply(call, result)); };
  async function open(snapshot_id, revision = commit) {
    state.patchNavigator(git, { mode: 'branches' });
    const opening = state.openSnapshot(git, 'head');
    answer({ kind: 'snapshot', snapshot_id, commit: revision, tip: revision, recent: null, reference: 'HEAD',
      root: '/fixture/launch', read_only: true });
    const id = await opening;
    answer({ kind: 'tree', snapshot_id, commit: revision, path: '', entries: [], moved: false, incomplete: false });
    const read = state.readSnapshot(id, 'blob', 'a');
    answer({ kind: 'blob', snapshot_id, commit: revision, path: 'a', text: 'committed', read_only: true });
    await read;
    return id;
  }
  const first = await open('pin');
  const comparison = state.compareSnapshot(first);
  answer(wsFile(calls.at(-1), 'working'));
  await comparison;
  const missing = state.compareSnapshot(first);
  assert.equal(state.getDocument(first).compared, null);
  calls.at(-1).reject(Object.assign(new Error('unreadable'), { status: 403, code: 'read_denied' }));
  await missing;
  assert.equal(state.getDocument(first).compared, null);
  assert.equal(state.getDocument(first).blob.text, 'committed');
  const binary = state.compareSnapshot(first);
  answer(wsFile(calls.at(-1), 'a\0b'));
  await binary;
  assert.match(state.getDocument(first).error, /Binary/);
  assert.equal(state.getDocument(first).compared, null);
  const refresh = state.compareSnapshot(first), stale = calls.at(-1);
  const next = state.readSnapshot(first, 'blob', 'b');
  assert.ok(stale.signal.aborted);
  answer({ kind: 'blob', snapshot_id: 'pin', commit, path: 'b', text: 'other', read_only: true });
  stale.resolve(wsReply(stale, wsFile(stale, 'stale working bytes')));
  await Promise.all([refresh, next]);
  assert.equal(state.getDocument(first).blob.path, 'b');
  assert.equal(state.getDocument(first).compared, null);
  assert.equal(state.getDocument(first).fileView, 'source');
  const history = state.snapshotHistory(first), historyCall = calls.at(-1);
  const navigate = state.readSnapshot(first, 'tree', 'different');
  assert.equal(historyCall.signal.aborted, true);
  historyCall.resolve(wsReply(historyCall, { kind: 'history', snapshot_id: 'pin', commit, path: 'b', page: 0,
    entries: [], more: false }));
  answer({ kind: 'tree', snapshot_id: 'pin', commit, path: 'different', entries: [], moved: false, incomplete: false });
  await Promise.all([history, navigate]);
  assert.equal(state.getDocument(first).history, null);
  assert.equal(state.snapshotHistory(first), false);
  const overview = state.snapshotOverview(first, commit);
  answer({ kind: 'overview', snapshot_id: 'pin', commit, parent: null, merge: false,
    details: { ...commitDetails, message: null },
    page: 0, page_size: 100, total: 1, entries: [{ path: 'added', status: 'A' }], read_only: true });
  assert.equal((await overview).entries[0].path, 'added');
  assert.equal(state.getDocument(first).blob, null);
  state.snapshotOverview(first, null);

  const select = state.selectWorktree(git, { inventory_id: 'inventory', item_id: 'item' });
  answer({ kind: 'context', context: { id: 'other', label: '/fixture/launch' }, agent_unchanged: true });
  await select;
  const other = await open('other-pin', 'e'.repeat(40)), count = calls.length;
  assert.deepEqual(state.comparisonChoices(first), []);
  assert.equal(state.getDocument(other).canCompareWorking, false);
  assert.equal(state.compareSnapshot(other), false);
  assert.equal(calls.length, count);
  const compare = state.compareSnapshot(other, 'commit', commit);
  assert.deepEqual(calls.at(-1).body.request,
    { op: 'snapshot_commit_blob', snapshot_id: 'other-pin', commit, path: 'a' });
  assert.equal(calls.at(-1).body.scope_id, 'other');
  answer({ kind: 'blob', snapshot_id: 'other-pin', commit: 'f'.repeat(40), path: 'a', text: 'wrong', read_only: true });
  assert.equal(await compare, null);
  assert.equal(state.getDocument(other).compared, null);
  const retry = state.compareSnapshot(other, 'commit', commit), late = calls.at(-1);
  state.compareSnapshot(other, 'source');
  assert.equal(late.signal.aborted, true);
  late.resolve(wsReply(late, { kind: 'blob', snapshot_id: 'other-pin', commit, path: 'a', text: 'late', read_only: true }));
  await retry;
  assert.equal(state.getDocument(other).compared, null);
});

test('snapshot reads never follow stale branch inventories or cross into remote sources', async () => {
  const { state, calls } = wsFixture({ wallTime: () => 1 });
  const local = { ...wsSource(), git_snapshots: true };
  state.setSource(local);
  const git = state.openContainer('git');
  state.patchNavigator(git, { mode: 'branches' });
  const listing = state.loadNavigator(git, { op: 'git_list', mode: 'branches' });
  calls[0].resolve(wsReply(calls[0], { context: 'launch-scope', mode: 'branches', inventory_id: 'inv',
    items: [{ id: 'id', label: 'main', key: 'main', kind: 'branch' }] }));
  await listing;
  await assert.rejects(state.openSnapshot(git, { inventory_id: 'old', item_id: 'id' }), /Refresh Branches/);
  const opening = state.openSnapshot(git, { inventory_id: 'inv', item_id: 'id' });
  state.setSource(local, { id: 'remote', expires_at: 1000000 });
  assert.equal(calls[1].signal.aborted, true);
  calls[1].resolve(wsReply(calls[1], {}));
  assert.equal(await opening, null);
  assert.deepEqual(state.listDocuments(), []);
  await assert.rejects(state.openSnapshot(state.openContainer('git'), 'head'), /Local Git/);
  assert.equal(calls.length, 2);
});

async function wsSettleFile(fixture, documentId, value) {
  const call = fixture.calls.at(-1);
  call.resolve(wsReply(call, wsFile(call, value)));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(fixture.state.getDocument(documentId).pending, false);
  return fixture.state.getDocument(documentId).data;
}

test('file questions disclose exactly the selected UTF-8 bytes across CRLF, never a fallback file', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const id = f.state.openFile(owner, 'src/lib.rs'), call = f.calls.at(-1);
  const text = '🚀\r\n雪\r\nx\r\nprivate';
  call.resolve(wsReply(call, { ...wsFile(call, text), file_sha256: 'a'.repeat(64) }));
  await new Promise(resolve => setImmediate(resolve));
  const doc = f.state.getDocument(id);
  const range = { from: 3, to: 6, first: 2, last: 3 };
  const review = reviewFileSource(doc, wsSource(), range);
  assert.equal(review.attachment, 'File: "src/lib.rs" · Lines 2–3\n雪\r\nx');
  assert.deepEqual([review.file.start, review.file.end, review.bytes], [6, 12, 6]);
  assert.equal(reviewFileSource(doc, wsSource(), { from: 3, to: 3 }).bytes, Buffer.byteLength(text));
  assert.throws(() => reviewFileSource(doc, wsSource(), null), /single range/);
  assert.throws(() => reviewFileSource(doc, wsSource(), {}), /single range/);
  assert.throws(() => reviewFileSource({ ...doc, remoteTargetId: 'peer' }, wsSource(), range), /browse-only/);
  assert.throws(() => reviewFileSource({ ...doc, delegated: true }, wsSource(), range), /browse-only/);
  assert.throws(() => reviewFileSource(doc, wsSource('replacement'), range), /browse-only/);
  assert.throws(() => reviewFileSource({ ...doc, data: { ...doc.data, text: 'a'.repeat(65536) } },
    wsSource(), { from: 0, to: 0 }), /64 KiB/);
});

test('Start here needs an owner-confirmed launch scope, not a matching folder label', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const local = { ...wsSource(), draft_scope: 'launch-scope' };
  const doc = f.state.openFile(owner, 'src/lib.rs');
  await wsSettleFile(f, doc);
  assert.equal(f.state.canStartHere(local, owner), true);
  assert.equal(f.state.canStartHere(local, null, doc), true);
  assert.equal(f.state.canStartHere(wsSource(), owner, doc), false);
  assert.equal(f.state.canStartHere({ ...local, source_id: 'another-owner' }, owner), false);
  f.state.setSource(wsSource(), { id: 'remote', expires_at: Date.now() * 1000 + 60000000 });
  assert.equal(f.state.canStartHere(local, f.state.openContainer('files')), false);
  assert.equal(f.calls.length, 1);
});

test('file changes require one successful direct call in the observed turn, not a path or reused call ID', () => {
  const event = { turn: 2, operation: 'edit', call: 'item', before: 'a', after: 'b' };
  const record = { status: 'succeeded', execution_site: 'local', output: { is_error: false },
    call: { name: 'edit', id: 'item', arguments: { path: 'alias', edits: [['雪\r\n', ''], ['x', 'y', true], ['z', 'z']] } } };
  const snapshot = { turns: [{ id: 1, tool_records: [record] }, { id: 2, tool_records: [record] }] };
  assert.equal(observedCall(snapshot, event).turn.id, 2);
  assert.deepEqual(editFragments(snapshot, event), [
    { before: '雪\r\n', after: '', all: false }, { before: 'x', after: 'y', all: true },
  ]);
  assert.equal(editFragments(snapshot, { ...event, before: null }), null);
  assert.equal(editFragments(snapshot, { ...event, turn: 3 }), null);
  assert.equal(editFragments(snapshot, { ...event, call: 'another' }), null);
  for (const change of [{ execution_site: 'remote' }, { status: 'running' }, { output: { is_error: true } }]) {
    snapshot.turns[1].tool_records = [{ ...record, ...change }];
    assert.equal(editFragments(snapshot, event), null);
  }
  snapshot.turns[1].tool_records = [record, record];
  assert.equal(editFragments(snapshot, event), null);

  const node = { ...event, node: { job: 'job1', coordinate: 1 } };
  snapshot.turns[1].tool_records = [record];
  assert.equal(observedCall(snapshot, node), null);
  snapshot.turns[1].tool_records = [{ ...record, call: { ...record.call, name: 'batch' } }];
  assert.equal(observedCall(snapshot, node).call.name, 'batch');
  assert.equal(editFragments(snapshot, node), null, 'never borrow replacement text from the parent');
  const mixed = { ...snapshot.turns[1].tool_records[0], status: 'failed', output: { is_error: true } };
  snapshot.turns[1].tool_records = [mixed];
  assert.equal(observedCall(snapshot, node).call.id, 'item', 'a successful node can have a failed parent');
  for (const change of [{ status: 'interrupted' }, { authored_call_v1: {} }, { execution_site: 'other' }]) {
    snapshot.turns[1].tool_records = [{ ...mixed, ...change }];
    assert.equal(observedCall(snapshot, node), null);
  }
  assert.notEqual(eventKey(node), eventKey(event));
  assert.notEqual(eventKey(node), eventKey({ ...node, node: { job: 'job1', coordinate: 2 } }));
});

test('file Git links keep both exact bases and never match a different scope or an escaped path', () => {
  const items = ['Staged', 'Unstaged'].map(group => ({ group, kind: 'change', path: 'src/雪.rs' }));
  const view = { kind: 'git', scope_id: 'root', inventory: { mode: 'changes', context: 'root', items } };
  const doc = { target: { scope_id: 'root' }, data: { path: 'src/雪.rs' } };
  assert.deepEqual(gitFileItems(view, doc), items);
  assert.deepEqual(gitFileItems({ ...view, scope_id: 'other' }, doc), []);
  assert.deepEqual(gitFileItems({ ...view, pending: true }, doc), []);
  doc.data.path = items[0].path = 'src/\\xff.rs';
  assert.deepEqual(gitFileItems(view, doc), []);
});

test('work filters build only observed ancestry and keep Git-only rows separate', () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const nav = () => f.state.getContainer(owner).navigator;
  assert.equal(nav().filter, 'all');
  const data = { actor: 'local', rows: [
    { path: 'src/a.js', status: 'changed', touch: { operation: 'edit', at: 123, node: { job: 'graph', coordinate: 2 } } },
    { path: 'src/b.js', status: 'other', git: { Staged: 'M', Unstaged: 'M' } },
  ] };
  f.state.patchNavigator(owner, { filter: 'changed', collapsed: ['other:src'] });
  const rows = activityRows(data, nav());
  assert.deepEqual(rows.map(row => row.entry.path), ['src', 'src/a.js', 'src']);
  assert.equal(rows[0].header, 'Agent changes · 1');
  assert.match(rows[1].detail, /Edited · Batch node 2/);
  assert.equal(rows[2].header, 'Other changes · 1');
  assert.equal(rows[0].touch, undefined);
  f.state.patchNavigator(owner, { query: 'B.js' });
  const [hit] = activityRows(data, nav());
  assert.equal(hit.entry.path, 'src/b.js');
  assert.match(hit.detail, /Staged M.*Unstaged M/);
  assert.equal(f.calls.length, 0);
  assert.throws(() => f.state.patchNavigator(owner, { filter: 'invalid' }));
});

test('Reveal reads just the parent of a deep search hit and respects newer navigation', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const doc = f.state.openFile(owner, 'src/lib.rs');
  await wsSettleFile(f, doc, 'read once');
  f.state.patchNavigator(owner, { filter: 'touched' });
  const reveal = f.state.revealDocument(doc), parent = f.calls.at(-1);
  assert.deepEqual(parent.body.request, { op: 'files', path: 'src' });
  f.state.patchNavigator(owner, { query: 'later' });
  parent.resolve(wsReply(parent, wsList(parent)));
  assert.equal(await reveal, false);
  assert.equal(f.state.getContainer(owner).navigator.query, 'later');
  assert.equal(f.state.getContainer(owner).navigator.filter, 'touched');
  assert.equal(await f.state.revealDocument(doc), true);
  assert.equal(f.state.getContainer(owner).navigator.filter, 'all');
  const { selected, query, view, directory } = f.state.getContainer(owner).navigator;
  assert.deepEqual({ selected, query, view, directory }, { selected: 'src/lib.rs', query: '', view: 'list', directory: 'src' });
  assert.equal(f.calls.length, 2);
  assert.equal(f.state.getDocument(doc).data.text, 'read once');
});

test('Reveal unfolds only the exact Git item and rejects a replaced inventory', async () => {
  const f = wsFixture(), owner = f.state.openContainer('git');
  async function inventory(inventory_id) {
    const loading = f.state.loadNavigator(owner, { op: 'git_list', mode: 'changes' }), call = f.calls.at(-1);
    call.resolve(wsReply(call, { inventory_id, mode: 'changes', context: call.body.scope_id,
      items: ['Staged', 'Unstaged'].map(group => ({ id: group, kind: 'change', group,
        label: 'lib.rs', key: group, path: 'src/lib.rs' })) }));
    assert.equal(await loading, true);
  }
  await inventory('before');
  const doc = f.state.openReview(owner, { inventory_id: 'before', item_id: 'Staged' });
  const read = f.calls.at(-1);
  read.resolve(wsReply(read, wsReview()));
  await new Promise(resolve => setImmediate(resolve));
  f.state.patchNavigator(owner, { query: 'other', view: 'tree', collapsed: ['Staged', 'dir:Staged:src', 'Unstaged'] });
  assert.equal(await f.state.revealDocument(doc), true);
  const { selected, collapsed } = f.state.getContainer(owner).navigator;
  assert.equal(selected, 'Staged');
  assert.deepEqual(collapsed, ['Unstaged']);
  const local = { ...wsSource(), draft_scope: 'launch-scope' };
  assert.equal(f.state.canStartHere(local, owner, doc), true);
  await inventory('replacement');
  assert.equal(f.state.canStartHere(local, null, doc), false);
  assert.equal(await f.state.revealDocument(doc), false);
  f.state.patchNavigator(owner, { mode: 'branches' });
  assert.equal(f.state.canStartHere(local, owner), false);
  assert.equal(f.calls.length, 3);
});

test('document labels disambiguate folders and machines without exposing expired paths', () => {
  const files = ['ui/src/index.js', 'api/src/index.js', 'ui/src/index.js'].map((path, id) =>
    ({ id, kind: 'file', data: { path }, remoteTargetId: id === 2 ? 'remote' : undefined }));
  files.push({ id: 3, kind: 'file', data: null, target: { path: 'private' } });
  assert.deepEqual([...documentLabels(files, doc => doc.remoteTargetId ? 'Lab' : 'Local').values()],
    ['index.js · Local · ui/src', 'index.js · Local · api/src', 'index.js · Lab']);
});

test('shipping workspace capabilities admit only launch Files and opaque known Git scopes', async () => {
  const f = wsFixture(), files = f.state.openContainer('files'), git = f.state.openContainer('git');
  assert.notEqual(files, git);
  assert.equal(f.state.getContainer(files).navigator.view, 'tree');
  assert.equal(f.state.getContainer(git).navigator.view, 'list');
  assert.equal(f.state.getContainer(files).scope_id, 'launch-scope');
  assert.throws(() => f.state.openContainer('files', '/tmp/forged'), /authorized/);
  assert.throws(() => f.state.openContainer('git', 'unknown'), /authorized/);
  const selecting = f.state.selectWorktree(git, { inventory_id: 'inventory-a', item_id: 'worktree-a' });
  const call = f.calls.at(-1);
  assert.deepEqual(call.body, { op: 'view', source_id: 'surface-owner', scope_id: 'launch-scope',
    request: { op: 'git_open', inventory_id: 'inventory-a', item_id: 'worktree-a' } });
  call.resolve(wsReply(call, { kind: 'context', context: { id: 'checkout-b', label: '/fixture/other' }, agent_unchanged: true }));
  assert.equal(await selecting, true);
  assert.equal(f.state.getContainer(git).scope_id, 'checkout-b');
  assert.equal(f.state.getContainer(files).scope_id, 'launch-scope');
  assert.throws(() => f.state.openContainer('files', 'checkout-b'), /authorized/);
  assert.equal(f.state.getContainer(f.state.openContainer('git', 'checkout-b')).scope_id, 'checkout-b');
});

test('pending File allocation is atomic, reused in its container and independent elsewhere', async () => {
  const f = wsFixture(), first = f.state.openContainer('files'), other = f.state.openContainer('files');
  const a = f.state.openFile(first, 'src/lib.rs'), b = f.state.openFile(other, 'src/lib.rs');
  assert.equal(f.state.openFile(first, 'src/lib.rs'), a);
  assert.equal(f.calls.length, 2);
  assert.notEqual(a, b);
  assert.equal(f.state.getDocument(a).containerId, first);
  assert.equal(f.state.getDocument(a).pending, true);
  assert.deepEqual(f.state.getDocument(a).target, { source_id: 'surface-owner', scope_id: 'launch-scope', path: 'src/lib.rs' });
  f.calls[1].resolve(wsReply(f.calls[1], wsFile(f.calls[1], 'other view')));
  f.calls[0].resolve(wsReply(f.calls[0], wsFile(f.calls[0], 'first view')));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getDocument(a).data.text, 'first view');
  assert.equal(f.state.getDocument(b).data.text, 'other view');
  assert.equal(f.events.some(event => event.type === 'activate'), false);
  assert.throws(() => { f.state.getDocument(a).target.path = 'changed'; }, TypeError);
});

test('same-window File reparenting retains exact identity, pending read and cache after origin closes', async () => {
  const f = wsFixture(), first = f.state.openContainer('files'), second = f.state.openContainer('files');
  const id = f.state.openFile(first, 'src/雪.rs'), read = f.calls.at(-1);
  const original = f.state.getDocument(id).target;
  assert.equal(f.state.moveDocument(id, first), false, 'same destination is a no-op');
  assert.equal(f.state.moveDocument(id, second), true);
  assert.equal(f.state.getDocument(id).containerId, second);
  assert.equal(f.state.getDocument(id).target, original, 'no new target authority');
  assert.equal(f.calls.length, 1, 'move never starts a second request');
  assert.equal(f.state.closeContainer(first), true);
  assert.equal(read.signal.aborted, false, 'origin close must not cancel a reparented view');
  read.resolve(wsReply(read, wsFile(read, 'retained pending read')));
  await new Promise(resolve => setImmediate(resolve));
  const result = f.state.getDocument(id).data;
  assert.equal(result.text, 'retained pending read');
  assert.equal(f.state.listDocuments().length, 1);
  assert.equal(f.state.openFile(second, 'src/雪.rs'), id, 'reparent remains canonical for that view');
  assert.equal(f.state.getDocument(id).data, result);
  assert.equal(f.state.closeContainer(second), true);
  assert.equal(f.state.getDocument(id), null);
});

test('document reparenting refuses collisions, foreign kinds and closed lifetimes atomically', async () => {
  const f = wsFixture(), a = f.state.openContainer('files'), b = f.state.openContainer('files');
  const git = f.state.openContainer('git');
  const first = f.state.openFile(a, 'src/a.rs'), second = f.state.openFile(b, 'src/a.rs');
  await wsSettleFile(f, second, 'destination content');
  const original = f.state.getDocument(first), before = f.state.listDocuments().length;
  assert.throws(() => f.state.moveDocument(first, git), /matching view/);
  assert.throws(() => f.state.moveDocument(first, b), /already open/);
  assert.throws(() => f.state.moveDocument('foreign-document', b), /no longer open/);
  assert.throws(() => f.state.moveDocument(first, 'forged-container'), /closed/);
  assert.equal(f.state.getDocument(first), original);
  assert.equal(f.state.listDocuments().length, before);
  assert.equal(f.calls.length, 2, 'rejected moves cannot dispatch new reads');
  assert.equal(f.state.closeDocument(second), true);
  assert.equal(f.state.moveDocument(first, b), true);
  const held = f.calls[0];
  f.state.closeContainer(b);
  assert.equal(held.signal.aborted, true);
  held.resolve(wsReply(held, wsFile(held, 'late redirected disclosure')));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getDocument(first), null);
  assert.equal(f.state.getContainer(a).kind, 'files');
});

test('moved Git review retains original checkout even when destination navigates elsewhere', async () => {
  const f = wsFixture(), a = f.state.openContainer('git'), b = f.state.openContainer('git');
  const alternate = f.state.selectWorktree(b, { inventory_id: 'worktrees', item_id: 'other' }), chosen = f.calls.at(-1);
  chosen.resolve(wsReply(chosen, { kind: 'context', context: { id: 'different-checkout', label: '/other' }, agent_unchanged: true }));
  assert.equal(await alternate, true);
  const id = f.state.openReview(a, { inventory_id: 'original-inventory', item_id: 'changed-file' });
  const held = f.calls.at(-1), original = f.state.getDocument(id).target;
  assert.equal(f.state.moveDocument(id, b), true);
  assert.equal(f.state.getDocument(id).target, original);
  assert.equal(f.state.getContainer(b).scope_id, 'different-checkout');
  f.state.closeContainer(a);
  held.resolve(wsReply(held, wsReview('immutable-from-launch')));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getDocument(id).target.scope_id, 'launch-scope');
  assert.equal(f.state.getDocument(id).target.review_id, 'immutable-from-launch');
  const snapshot = f.state.getDocument(id).data;
  assert.equal(f.state.toggleReviewed(id, snapshot), true);
  const refreshed = f.state.refreshDocument(id), reload = f.calls.at(-1);
  assert.equal(reload.body.scope_id, 'launch-scope');
  assert.deepEqual(reload.body.request, { op: 'review', review_id: 'immutable-from-launch' });
  reload.resolve(wsReply(reload, wsReview('immutable-from-launch')));
  assert.equal(await refreshed, true);
  assert.equal(f.state.getDocument(id).containerId, b);
  assert.equal(f.state.getDocument(id).data.id, 'immutable-from-launch');
  assert.equal(f.state.getDocument(id).reviewed, true);
  const replacement = f.state.refreshDocument(id), read = f.calls.at(-1);
  read.resolve(wsReply(read, wsReview('immutable-from-launch', { truncated: true })));
  await replacement;
  assert.equal(f.state.getDocument(id).reviewed, false);
  assert.equal(f.state.toggleReviewed(id, snapshot), false);
  assert.equal(f.events.some(event => event.type === 'activate'), false);
});

test('combined 32 document admission counts Agent/pins and preserves a pending duplicate at capacity', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  f.external(31);
  const id = f.state.openFile(owner, 'a.rs');
  assert.equal(f.state.openFile(owner, 'a.rs'), id);
  assert.throws(() => f.state.openFile(owner, 'b.rs'), /32/);
  assert.throws(() => f.state.assertCanOpenDocument(), /32/);
  assert.equal(f.state.listDocuments().length, 1);
  assert.equal(f.calls.length, 1);
  await wsSettleFile(f, id);
  f.external(30);
  assert.equal(f.state.assertCanOpenDocument(), true);
  f.external(Number.NaN);
  assert.throws(() => f.state.openFile(owner, 'c.rs'), /count/);
  assert.equal(f.state.listDocuments().length, 1);
});

test('container count and navigator metadata have independent bounded immutable state', () => {
  const f = wsFixture(), a = f.state.openContainer('files'), b = f.state.openContainer('git');
  f.state.patchNavigator(a, { query: '雪', view: 'list', expanded: ['', 'src'], selected: 'src/lib.rs' });
  f.state.patchNavigator(b, { mode: 'branches', collapsed: ['branch/group'] });
  assert.equal(f.state.getContainer(a).navigator.query, '雪');
  assert.equal(f.state.getContainer(b).navigator.query, '');
  assert.equal(f.state.getContainer(a).navigator.mode, 'changes');
  assert.equal(f.state.getContainer(b).navigator.mode, 'branches');
  const before = f.state.getContainer(a);
  for (const patch of [{ root: '/forged' }, { query: 'x'.repeat(257) }, { expanded: Array(257).fill('x') },
    { collapsed: ['same', 'same'] }, { selected: 'bad\nname' }, { mode: 'checkout' },
    { expanded: Array.from({ length: 16 }, (_, i) => `${i}${'x'.repeat(8190)}`) }]) {
    assert.throws(() => f.state.patchNavigator(a, patch));
    assert.equal(f.state.getContainer(a), before);
  }
  assert.throws(() => before.navigator.expanded.push('changed'), TypeError);
  for (let index = 2; index < 8; index++) f.state.openContainer('files');
  assert.throws(() => f.state.openContainer('files'), /8/);
  assert.equal(f.state.listContainers().length, WORKSPACE_VIEW_LIMITS.containers);
});

test('close/reopen real deferred replies cannot populate a reused resource lifetime', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const first = f.state.openFile(owner, 'same.rs'), held = f.calls[0];
  f.state.closeDocument(first);
  const next = f.state.openFile(owner, 'same.rs');
  assert.notEqual(first, next);
  assert.equal(held.signal.aborted, true);
  f.calls[1].resolve(wsReply(f.calls[1], wsFile(f.calls[1], 'fresh')));
  held.resolve(wsReply(held, wsFile(held, 'obsolete')));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getDocument(first), null);
  assert.equal(f.state.getDocument(next).data.text, 'fresh');
});

test('explicit document refresh fences the held earlier reply and preserves equal snapshot identity', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files'), id = f.state.openFile(owner, 'a.rs');
  const first = await wsSettleFile(f, id, 'stable');
  const heldRead = f.state.refreshDocument(id), held = f.calls.at(-1);
  const refresh = f.state.refreshDocument(id), fresh = f.calls.at(-1);
  assert.equal(held.signal.aborted, true);
  fresh.resolve(wsReply(fresh, wsFile(fresh, 'stable')));
  assert.equal(await refresh, true);
  assert.equal(f.state.getDocument(id).data, first);
  held.resolve(wsReply(held, wsFile(held, 'old')));
  assert.equal(await heldRead, false);
  assert.equal(f.state.getDocument(id).data, first);
  const changed = f.state.refreshDocument(id), changedCall = f.calls.at(-1);
  changedCall.resolve(wsReply(changedCall, wsFile(changedCall, 'changed')));
  assert.equal(await changed, true);
  assert.notEqual(f.state.getDocument(id).data, first);
});

test('physical request slots remain bounded until ignored abort Promises actually settle', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const ids = Array.from({ length: 4 }, (_, index) => f.state.openFile(owner, `${index}.rs`));
  const waiting = f.state.openFile(owner, 'waiting.rs');
  assert.equal(f.calls.length, 4);
  assert.match(f.state.getDocument(waiting).error, /busy/);
  ids.forEach(id => f.state.closeDocument(id));
  assert.equal(f.calls.every(call => call.signal.aborted), true);
  assert.equal(await f.state.refreshDocument(waiting), false);
  assert.equal(f.calls.length, 4);
  f.calls.forEach(call => call.resolve(wsReply(call, wsFile(call, 'obsolete'))));
  await new Promise(resolve => setImmediate(resolve));
  const retry = f.state.refreshDocument(waiting), call = f.calls.at(-1);
  assert.equal(f.calls.length, 5);
  call.resolve(wsReply(call, wsFile(call, 'admitted later')));
  assert.equal(await retry, true);
  assert.equal(f.state.getDocument(waiting).data.text, 'admitted later');
});

test('close container scrubs all its cache/metadata before any synchronous abort callback', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const a = f.state.openFile(owner, 'a.rs'); await wsSettleFile(f, a, 'protected A');
  const b = f.state.openFile(owner, 'b.rs'); await wsSettleFile(f, b, 'protected B');
  f.state.patchNavigator(owner, { query: 'private query', expanded: ['', 'private/path'] });
  const read = f.state.refreshDocument(a), held = f.calls.at(-1);
  let rendered = f.state.listDocuments().map(document => document.data);
  f.observe(() => { rendered = f.state.listDocuments().map(document => document.data); });
  let atAbort;
  held.signal.addEventListener('abort', () => { atAbort = {
    container: f.state.getContainer(owner), documents: f.state.listDocuments(), rendered,
  }; });
  assert.equal(f.state.closeContainer(owner), true);
  assert.equal(atAbort.container, null);
  assert.deepEqual(atAbort.documents, []);
  assert.deepEqual(atAbort.rendered, [], 'UI subscriber must clear before synchronous transport abort callbacks');
  held.resolve(wsReply(held, wsFile(held, 'late')));
  assert.equal(await read, false);
});

test('source replacement clears same-named scopes, pending data and metadata before abort callbacks', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files'), id = f.state.openFile(owner, 'a.rs');
  await wsSettleFile(f, id, 'protected');
  const reading = f.state.refreshDocument(id), held = f.calls.at(-1);
  let atAbort;
  held.signal.addEventListener('abort', () => { atAbort = [f.state.listContainers().length, f.state.listDocuments().length]; });
  f.state.setSource(wsSource('replacement-owner'));
  assert.deepEqual(atAbort, [0, 0]);
  const freshOwner = f.state.openContainer('files'), fresh = f.state.openFile(freshOwner, 'a.rs');
  assert.notEqual(freshOwner, owner);
  assert.notEqual(fresh, id);
  assert.equal(f.calls.at(-1).body.source_id, 'replacement-owner');
  held.resolve(wsReply(held, wsFile(held, 'old protected')));
  assert.equal(await reading, false);
  assert.equal(f.state.getDocument(fresh).data, null);
  await wsSettleFile(f, fresh, 'new source');
});

test('remote read freshness scrubs navigation and refuses late replies without inventing grant expiry', async () => {
  let now = 0;
  const f = wsFixture({ now: () => now, wallTime: () => now });
  f.state.setSource(wsSource('remote'), { id: 'target', expires_at: 60000000 });
  const owner = f.state.openContainer('files');
  const load = f.state.loadNavigator(owner, { op: 'files', path: '' });
  const listing = f.calls.at(-1);
  listing.resolve(wsReply(listing, wsList(listing)));
  assert(await load);
  f.state.patchNavigator(owner, { query: 'secret', selected: 'src/lib.rs' });
  const id = f.state.openFile(owner, 'src/lib.rs');
  await wsSettleFile(f, id, 'protected');
  const pending = f.state.refreshDocument(id), held = f.calls.at(-1);
  now = WORKSPACE_VIEW_LIMITS.freshnessMs;
  assert.equal(f.state.getDocument(id).data, null); // synchronous access, before a timer
  assert.match(f.state.getDocument(id).error, /timed out/);
  assert.equal(f.state.getContainer(owner).navigator.query, '');
  assert.deepEqual(f.state.getContainer(owner).listings, {});
  held.resolve(wsReply(held, wsFile(held, 'late')));
  assert.equal(await pending, false);
  const retry = f.state.refreshDocument(id), fresh = f.calls.at(-1);
  assert.deepEqual(fresh.body, held.body);
  fresh.resolve(wsReply(fresh, wsFile(fresh, 'fresh')));
  assert(await retry);
  now = 60000;
  assert.match(f.state.getDocument(id).error, /grant expired/);
  assert.equal(await f.state.refreshDocument(id), false);
  assert.equal(f.calls.at(-1), fresh, 'no dispatch after grant expiry');
});

test('direct opens use one pinned read, preserve previews and reuse only exact tabs', async () => {
  const f = wsFixture(), files = f.state.openContainer('files'), other = f.state.openContainer('files');
  const git = f.state.openContainer('git'), reads = [];
  let fileText = 'file text 雪';
  const pin = {
    authorityKey: 'local:surface-owner',
    reader: async body => {
      reads.push(body);
      const call = { body };
      if (body.request.op !== 'file') return wsReply(call, wsReview('review-' + body.request.item_id));
      if (fileText === null) throw Object.assign(new Error('File not readable'), { status: 403, code: 'read_denied' });
      return wsReply(call, wsFile(call, fileText));
    },
  };
  const file = f.state.openFile(files, 'src/lib.rs', pin);
  assert.equal(f.state.openFile(other, 'src/lib.rs', pin), file);
  const staged = { inventory_id: 'inv', item_id: 'staged' };
  const diff = f.state.openReview(git, staged, pin);
  assert.equal(f.state.openReview(git, staged, pin), diff);
  const unstaged = f.state.openReview(git, { ...staged, item_id: 'unstaged' }, pin);
  assert.notEqual(unstaged, diff);
  assert.equal(f.calls.length, 0, 'no provisional follower read');
  assert.equal(reads.length, 3);

  const preview = f.state.openFile(other, 'src/lib.rs');
  assert.notEqual(preview, file);
  await wsSettleFile(f, preview, 'independent preview');
  assert.equal(f.state.pinDocument(preview, pin.reader, pin.authorityKey), file);
  assert.equal(f.state.getDocument(preview).data.text, 'independent preview');
  assert.equal(f.state.getDocument(file).data.text, 'file text 雪');
  assert.equal(f.state.getDocument(unstaged).data.id, 'review-unstaged');
  f.state.closeContainer(files);
  assert.equal(f.state.openFile(other, 'src/lib.rs', pin), file);
  assert.equal(reads.length, 3);

  fileText = null;
  assert.equal(await f.state.refreshDocument(file), false);
  assert.equal(f.state.getDocument(file).data, null);
  fileText = 'replacement';
  assert.equal(f.state.openFile(other, 'src/lib.rs', pin), file);
  assert.equal(f.state.openFile(other, 'src/lib.rs', pin), file);
  assert.equal(reads.length, 5, 'reopening the denied pin starts one read, even when selected again while pending');
  assert.deepEqual(reads.at(-1), reads[0]);
  await new Promise(resolve => f.observe(resolve));
  assert.equal(f.state.getDocument(file).data.text, 'replacement');
  assert.equal(f.state.getDocument(preview).data.text, 'independent preview');

  f.state.setSource(wsSource('other-source'));
  assert.notEqual(f.state.openFile(f.state.openContainer('files'), 'src/lib.rs', pin), file);
});

test('explicitly pinned breakout survives follower source replacement on its exact reader', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const id = f.state.openFile(owner, 'src/lib.rs');
  const original = await wsSettleFile(f, id, 'local pinned bytes');
  const pinnedCalls = [];
  const pinnedReader = (body, options) => new Promise((resolve, reject) =>
    pinnedCalls.push({ body, ...options, resolve, reject }));
  assert.equal(f.state.pinDocument(id, pinnedReader, 'active-target:local:surface-owner'), id);
  assert.equal(f.state.getDocument(id).pinned, true);
  assert.equal(f.state.getDocument(id).data, original);
  assert.equal(f.state.getDocument(id).containerId, owner);

  f.state.setSource({ source_id: 'surface-remote', view_root: { id: 'remote-root', label: '/remote' } });
  assert.equal(f.state.listContainers().length, 0, 'followers are discarded for explicit rebind');
  assert.equal(f.state.getDocument(id).data, original, 'pinned snapshot stays on its original source');
  assert.deepEqual(f.state.getDocument(id).target,
    { source_id: 'surface-owner', scope_id: 'launch-scope', path: 'src/lib.rs' });

  const refresh = f.state.refreshDocument(id);
  const call = pinnedCalls.at(-1);
  assert.deepEqual(call.body, {
    op: 'view', source_id: 'surface-owner', scope_id: 'launch-scope',
    request: { op: 'file', path: 'src/lib.rs' },
  });
  call.resolve({ source_id: 'surface-owner', scope_id: 'launch-scope',
    result: { context: 'launch-scope', path: 'src/lib.rs', text: 'still local', read_only: true } });
  assert.equal(await refresh, true);
  assert.equal(f.state.getDocument(id).data.text, 'still local');
  const missing = f.state.refreshDocument(id);
  pinnedCalls.at(-1).reject(Object.assign(new Error('missing'), { status: 404 }));
  assert.equal(await missing, false);
  assert.equal(f.state.getDocument(id).data.text, 'still local', 'ordinary pin has no delegated ticket');
  assert.equal(f.state.unpinDocument(id), false, 'cannot silently rebind a pin after its follower container is gone');
  const replacement = f.state.openContainer('files');
  assert.throws(() => f.state.moveDocument(id, replacement), /independently pinned/);
});

test('delegated document survives ordinary source replacement and cannot move into a navigator scope', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const ordinary = f.state.openFile(owner, 'src/lib.rs'); await wsSettleFile(f, ordinary, 'ordinary bytes');
  const calls = [];
  const reader = (body, options) => new Promise((resolve, reject) => calls.push({ body, ...options, resolve, reject }));
  const target = { source_id: 'delegated-source', scope_id: 'delegated-scope', path: 'src/lib.rs' };
  const delegated = f.state.openDelegatedDocument('file', target, reader, 'delegated-surface:ticket-a:1');
  assert.equal(f.state.getDocument(delegated).delegated, true);
  assert.equal(f.state.getDocument(delegated).containerId, null);
  const loading = f.state.refreshDocument(delegated), call = calls.at(-1);
  call.resolve({ source_id: target.source_id, scope_id: target.scope_id,
    result: { context: target.scope_id, path: target.path, text: 'delegated bytes', read_only: true } });
  assert.equal(await loading, true);
  const held = f.state.getDocument(delegated).data;
  f.state.setSource(wsSource('replacement-owner'));
  assert.equal(f.state.getDocument(ordinary), null);
  assert.equal(f.state.getDocument(delegated).data, held, 'independent grant survives owner navigator replacement');
  const replacement = f.state.openContainer('files');
  assert.throws(() => f.state.moveDocument(delegated, replacement), /delegated document/);
});

test('delegated grant denial scrubs only that authority lifetime for the same exact File', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const ordinary = f.state.openFile(owner, 'src/lib.rs'); await wsSettleFile(f, ordinary, 'owner bytes');
  const target = { source_id: 'delegated-source', scope_id: 'delegated-scope', path: 'src/lib.rs' };
  const aCalls = [], bCalls = [];
  const deferred = calls => (body, options) => new Promise((resolve, reject) => calls.push({ body, ...options, resolve, reject }));
  const a = f.state.openDelegatedDocument('file', target, deferred(aCalls), 'delegated-surface:ticket-a:1');
  const b = f.state.openDelegatedDocument('file', target, deferred(bCalls), 'delegated-surface:ticket-b:2');
  assert.notEqual(a, b, 'same resource under distinct grants is never deduplicated');
  const ar = f.state.refreshDocument(a), br = f.state.refreshDocument(b);
  for (const [call, value] of [[aCalls[0], 'grant A bytes'], [bCalls[0], 'grant B bytes']]) {
    call.resolve({ source_id: target.source_id, scope_id: target.scope_id,
      result: { context: target.scope_id, path: target.path, text: value, read_only: true } });
  }
  assert.equal(await ar, true); assert.equal(await br, true);
  assert.equal(f.state.getDocument(a).data.text, 'grant A bytes');
  assert.equal(f.state.getDocument(b).data.text, 'grant B bytes');
  const denied = f.state.refreshDocument(a), deniedCall = aCalls.at(-1);
  deniedCall.reject(Object.assign(new Error('grant revoked'), { status: 403 }));
  assert.equal(await denied, false);
  assert.equal(f.state.getDocument(a).data, null);
  assert.equal(f.state.getDocument(a).unavailable, true);
  assert.equal(f.state.getDocument(b).data.text, 'grant B bytes');
  assert.equal(f.state.getDocument(ordinary).data.text, 'owner bytes');
  assert.equal(f.state.getDocument(b).unavailable, false);
});

test('ticket expiry scrubs a delegated File or Review without dropping an independent copy', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const ordinary = f.state.openFile(owner, 'src/lib.rs');
  await wsSettleFile(f, ordinary, 'owner bytes');
  for (const kind of ['file', 'review']) {
    const target = { source_id: 'surface-owner', scope_id: 'launch-scope',
      ...(kind === 'file' ? { path: 'src/lib.rs' } : { review_id: 'review-original' }) };
    const calls = [];
    const reader = body => {
      const deferred = Promise.withResolvers();
      calls.push({ ...deferred, body });
      return deferred.promise;
    };
    const doc = f.state.openDelegatedDocument(kind, target, reader, 'delegated-surface:' + kind);
    const initial = f.state.refreshDocument(doc);
    const response = wsReply(calls[0], kind === 'file' ? wsFile(calls[0]) : wsReview());
    calls[0].resolve(response);
    assert(await initial);
    const data = f.state.getDocument(doc).data;
    if (kind === 'review') assert(f.state.toggleReviewed(doc, data));
    const other = f.state.openDelegatedDocument(kind, target, async () => response, 'other-grant:' + kind);
    assert(await f.state.refreshDocument(other));
    const copy = f.state.getDocument(other).data;

    const failed = f.state.refreshDocument(doc);
    calls.at(-1).reject(Object.assign(new Error('unavailable'), { status: 503 }));
    assert.equal(await failed, false);
    assert.equal(f.state.getDocument(doc).data, data, 'a temporary failure is not a denial');

    const late = f.state.refreshDocument(doc), held = calls.at(-1);
    const expired = f.state.refreshDocument(doc);
    calls.at(-1).reject(Object.assign(new Error('delegated handoff unavailable'), { status: 404 }));
    assert.equal(await expired, false);
    held.resolve(response);
    assert.equal(await late, false);
    const view = f.state.getDocument(doc);
    assert.equal(view.data, null);
    assert.equal(view.unavailable, true);
    assert.equal(view.reviewed, false);
    assert.equal(view.pending, false);
    assert.equal(f.state.getDocument(other).data, copy);
    assert.equal(f.state.getDocument(ordinary).data.text, 'owner bytes');
  }
});

test('delegated authentication expiry scrubs every ordinary and delegated browser cache', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const ordinary = f.state.openFile(owner, 'src/lib.rs'); await wsSettleFile(f, ordinary, 'owner bytes');
  const target = { source_id: 'delegated-source', scope_id: 'delegated-scope', path: 'src/lib.rs' };
  const calls = [];
  const reader = (body, options) => new Promise((resolve, reject) => calls.push({ body, ...options, resolve, reject }));
  const delegated = f.state.openDelegatedDocument('file', target, reader, 'delegated-surface:ticket-auth:3');
  const first = f.state.refreshDocument(delegated);
  calls[0].resolve({ source_id: target.source_id, scope_id: target.scope_id,
    result: { context: target.scope_id, path: target.path, text: 'delegated bytes', read_only: true } });
  assert.equal(await first, true);
  const expired = f.state.refreshDocument(delegated);
  calls.at(-1).reject(Object.assign(new Error('browser expired'), { status: 401 }));
  assert.equal(await expired, false);
  assert.deepEqual(f.state.listDocuments(), []);
  assert.deepEqual(f.state.listContainers(), []);
});

test('typed scope denial scrubs all matching scope data and derived labels before abort, preserving another scope', async () => {
  const f = wsFixture(), files = f.state.openContainer('files'), git = f.state.openContainer('git');
  const selecting = f.state.selectWorktree(git, { inventory_id: 'i', item_id: 'w' }), select = f.calls.at(-1);
  select.resolve(wsReply(select, { kind: 'context', context: { id: 'other-scope', label: '/other' }, agent_unchanged: true }));
  await selecting;
  const other = f.state.openReview(git, { inventory_id: 'j', item_id: 'd' }), review = f.calls.at(-1);
  review.resolve(wsReply(review, wsReview())); await new Promise(resolve => setImmediate(resolve));
  const preserved = f.state.getDocument(other).data;
  const a = f.state.openFile(files, 'a.rs'); await wsSettleFile(f, a, 'private');
  const b = f.state.openFile(files, 'b.rs'); await wsSettleFile(f, b, 'private two');
  f.state.patchNavigator(files, { query: 'private query', expanded: ['private'] });
  const heldRead = f.state.refreshDocument(a), held = f.calls.at(-1);
  let rendered = f.state.listDocuments().filter(document => document.target.scope_id === 'launch-scope').map(document => document.data);
  f.observe(() => { rendered = f.state.listDocuments().filter(document => document.target.scope_id === 'launch-scope').map(document => document.data); });
  let scrubbedAtAbort = false;
  held.signal.addEventListener('abort', () => { scrubbedAtAbort = !f.state.getDocument(a).data && !f.state.getDocument(b).data
    && rendered.every(value => value === null) && f.state.getContainer(files).navigator.query === '' && f.state.getContainer(files).label === 'Unavailable scope'; });
  const denied = f.state.refreshDocument(b), call = f.calls.at(-1);
  call.reject(Object.assign(new Error('scope revoked'), { status: 403, code: 'scope_denied', source_id: 'surface-owner', scope_id: 'launch-scope' }));
  assert.equal(await denied, false);
  assert.equal(scrubbedAtAbort, true);
  assert.equal(f.state.getDocument(a).unavailable, true);
  assert.equal(f.state.getDocument(other).data, preserved);
  assert.throws(() => f.state.openContainer('files'), /unavailable/);
  held.resolve(wsReply(held, wsFile(held, 'obsolete')));
  assert.equal(await heldRead, false);
  const retry = f.state.refreshDocument(a), fresh = f.calls.at(-1);
  fresh.resolve(wsReply(fresh, wsFile(fresh, 'explicitly authorized')));
  assert.equal(await retry, true);
  assert.equal(f.state.getDocument(a).unavailable, false);
});

for (const error of [{ status: 401 }, { status: 403, code: 'source_changed', source_id: 'surface-owner', scope_id: 'launch-scope' }]) {
  test(`auth/source denial ${error.status}/${error.code || 'auth'} closes all views without adopting error echoes`, async () => {
    const f = wsFixture(), owner = f.state.openContainer('files'), id = f.state.openFile(owner, 'a.rs');
    f.calls[0].reject(Object.assign(new Error('denied'), error));
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(f.state.getDocument(id), null);
    assert.deepEqual(f.state.listContainers(), []);
    assert.throws(() => f.state.openContainer('files'), /source unavailable/);
  });
}

test('navigator search/query and explicit refresh fence held old listings, searches and palette results', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const listing = f.state.loadNavigator(owner, { op: 'files', path: '' }), listCall = f.calls.at(-1);
  const searching = f.state.loadNavigator(owner, { op: 'file_search', query: 'old' }), searchCall = f.calls.at(-1);
  f.state.patchNavigator(owner, { query: 'new' });
  assert.equal(searchCall.signal.aborted, true);
  const control = new AbortController();
  const palette = f.state.searchFiles(owner, 'palette', 80, { signal: control.signal }), paletteCall = f.calls.at(-1);
  const refreshed = f.state.refreshNavigator(owner), fresh = f.calls.at(-1);
  assert.equal(listCall.signal.aborted, true);
  assert.equal(paletteCall.signal.aborted, true);
  fresh.resolve(wsReply(fresh, wsList(fresh)));
  await new Promise(resolve => setImmediate(resolve));
  const freshSearch = f.calls.at(-1);
  assert.equal(freshSearch.body.request.query, 'new');
  freshSearch.resolve(wsReply(freshSearch, { context: 'launch-scope', query: 'new', entries: [] }));
  assert.equal(await refreshed, true);
  listCall.resolve(wsReply(listCall, wsList(listCall)));
  searchCall.resolve(wsReply(searchCall, { context: 'launch-scope', query: 'old', entries: [] }));
  paletteCall.resolve(wsReply(paletteCall, { context: 'launch-scope', query: 'palette', entries: [] }));
  assert.equal(await listing, false); assert.equal(await searching, false); assert.equal(await palette, null);
  assert.equal(f.state.getContainer(owner).search.query, 'new');
  assert.equal(f.state.getContainer(owner).listings[''].entries[0].path, 'src/lib.rs');
});

test('foreign palette search is cancellable, uses shared physical slots and never changes navigator search', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  f.state.patchNavigator(owner, { query: 'navigator' });
  const control = new AbortController(), pending = f.state.searchFiles(owner, 'palette', 80, { signal: control.signal });
  const held = f.calls.at(-1);
  control.abort();
  assert.equal(held.signal.aborted, true);
  assert.equal(f.state.getContainer(owner).navigator.query, 'navigator');
  held.resolve(wsReply(held, { context: 'launch-scope', query: 'palette', entries: [] }));
  assert.equal(await pending, null);
  assert.equal(f.state.getContainer(owner).search, null);
  const aborted = new AbortController(); aborted.abort();
  assert.equal(await f.state.searchFiles(owner, 'already aborted', 80, { signal: aborted.signal }), null);
  assert.equal(f.calls.length, 1);
});

test('worktree selection changes only its navigator while in-flight immutable reviews keep original scope', async () => {
  const f = wsFixture(), a = f.state.openContainer('git'), b = f.state.openContainer('git');
  const doc = f.state.openReview(a, { inventory_id: 'original-inventory', item_id: 'change' }), read = f.calls.at(-1);
  const selecting = f.state.selectWorktree(a, { inventory_id: 'worktrees', item_id: 'checkout' }), selection = f.calls.at(-1);
  selection.resolve(wsReply(selection, { kind: 'context', context: { id: 'other-checkout', label: '/other' }, agent_unchanged: true }));
  assert.equal(await selecting, true);
  read.resolve(wsReply(read, wsReview('original-review')));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getContainer(a).scope_id, 'other-checkout');
  assert.equal(f.state.getContainer(b).scope_id, 'launch-scope');
  assert.deepEqual(f.state.getDocument(doc).target, { source_id: 'surface-owner', scope_id: 'launch-scope', review_id: 'original-review' });
  const refreshed = f.state.refreshDocument(doc), fresh = f.calls.at(-1);
  assert.equal(fresh.body.scope_id, 'launch-scope');
  assert.deepEqual(fresh.body.request, { op: 'review', review_id: 'original-review' });
  fresh.resolve(wsReply(fresh, wsReview('original-review')));
  assert.equal(await refreshed, true);
});

test('wrong source/scope/review replies and expired inventory errors never silently retarget a view', async () => {
  const f = wsFixture(), owner = f.state.openContainer('git');
  const doc = f.state.openReview(owner, { inventory_id: 'i', item_id: 'd' }), call = f.calls.at(-1);
  call.resolve({ source_id: 'foreign', scope_id: 'launch-scope', result: wsReview() });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.state.getDocument(doc).data, null);
  assert.match(f.state.getDocument(doc).error, /exact source/);
  const retry = f.state.refreshDocument(doc), retried = f.calls.at(-1);
  retried.resolve(wsReply(retried, wsReview('exact-review'))); await retry;
  const original = f.state.getDocument(doc).data;
  const wrong = f.state.refreshDocument(doc), other = f.calls.at(-1);
  other.resolve(wsReply(other, wsReview('wrong-review')));
  assert.equal(await wrong, false);
  assert.equal(f.state.getDocument(doc).data, original);
  assert.equal(f.state.getDocument(doc).target.review_id, 'exact-review');
  const expired = f.state.refreshDocument(doc), gone = f.calls.at(-1);
  gone.reject(Object.assign(new Error('Refresh the inventory explicitly'), { status: 409, code: 'refresh_required' }));
  assert.equal(await expired, false);
  assert.equal(f.state.getDocument(doc).data, original);
  assert.match(f.state.getDocument(doc).error, /explicitly/);
  assert.throws(() => f.state.openReview(owner, { op: 'review', review_id: 'forged' }), /inventory target/);
});

test('cache limits reject new data without evicting authorized visible snapshots', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const large = 'x'.repeat(3 * 1024 * 1024);
  const first = f.state.openFile(owner, 'a.rs'); const a = await wsSettleFile(f, first, large);
  const second = f.state.openFile(owner, 'b.rs'); const b = await wsSettleFile(f, second, large);
  const overflow = f.state.openFile(owner, 'c.rs'); await wsSettleFile(f, overflow, large);
  assert.equal(f.state.getDocument(overflow).data, null);
  assert.match(f.state.getDocument(overflow).error, /8 MiB/);
  assert.equal(f.state.getDocument(first).data, a); assert.equal(f.state.getDocument(second).data, b);
  const oversized = f.state.openFile(owner, 'oversized.rs'); await wsSettleFile(f, oversized, 'x'.repeat(WORKSPACE_VIEW_LIMITS.replyBytes));
  assert.equal(f.state.getDocument(oversized).data, null);
  assert.match(f.state.getDocument(oversized).error, /4 MiB/);
  f.state.closeDocument(first);
  const retry = f.state.refreshDocument(overflow), call = f.calls.at(-1);
  call.resolve(wsReply(call, wsFile(call, large)));
  assert.equal(await retry, true);
  assert.equal(f.state.getDocument(second).data, b);
});

test('directory caching is bounded without evicting earlier authorized directories', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  for (let index = 0; index < WORKSPACE_VIEW_LIMITS.directories + 1; index++) {
    const pending = f.state.loadNavigator(owner, { op: 'files', path: `dir${index}` }), call = f.calls.at(-1);
    call.resolve(wsReply(call, wsList(call)));
    assert.equal(await pending, index < WORKSPACE_VIEW_LIMITS.directories);
  }
  assert.equal(Object.keys(f.state.getContainer(owner).listings).length, WORKSPACE_VIEW_LIMITS.directories);
  assert.equal(f.state.getContainer(owner).listings.dir0.path, 'dir0');
  assert.match(f.state.getContainer(owner).error, /Directory cache/);
});

test('workspace identifiers use checked monotonic safe integers and disposal admits no more work', () => {
  assert.equal(checkedWorkspaceSequence(Number.MAX_SAFE_INTEGER - 1), Number.MAX_SAFE_INTEGER);
  for (const value of [-1, 1.5, Number.NaN, Number.MAX_SAFE_INTEGER]) assert.throws(() => checkedWorkspaceSequence(value), /exhausted/);
  const f = wsFixture(), owner = f.state.openContainer('files');
  for (const path of ['/root', '../escape', 'a/../b', 'a//b', 'bad\\name', 'bad\nname']) assert.throws(() => f.state.openFile(owner, path), /relative path/);
  assert.equal(f.calls.length, 0);
  f.state.dispose();
  assert.throws(() => f.state.setSource(wsSource()), /Invalid/);
  assert.throws(() => f.state.openContainer('files'), /unavailable/);
});

test('ordinary explicit refresh preserves Git mode/view and Files query/tree metadata coherently', async () => {
  const f = wsFixture(), git = f.state.openContainer('git'), files = f.state.openContainer('files');
  f.state.patchNavigator(git, { mode: 'worktrees', view: 'list', query: 'checkout', collapsed: ['group'], selected: 'selected' });
  const gitBefore = f.state.getContainer(git).navigator;
  const gitRefresh = f.state.refreshNavigator(git), call = f.calls.at(-1);
  assert.equal(call.body.request.mode, 'worktrees');
  assert.equal(f.state.getContainer(git).navigator, gitBefore);
  call.resolve(wsReply(call, { inventory_id: 'worktree-inventory', context: 'launch-scope', root: '/fixture/launch', mode: 'worktrees', branch: null, head: null, items: [] }));
  assert.equal(await gitRefresh, true);
  assert.equal(f.state.getContainer(git).inventory.mode, f.state.getContainer(git).navigator.mode);
  f.state.patchNavigator(files, { query: 'lib', expanded: ['', 'src'], view: 'list', selected: 'src/lib.rs' });
  const before = f.state.getContainer(files).navigator;
  const fileRefresh = f.state.refreshNavigator(files), listing = f.calls.at(-1);
  assert.equal(f.state.getContainer(files).navigator, before);
  listing.resolve(wsReply(listing, wsList(listing)));
  await new Promise(resolve => setImmediate(resolve));
  const search = f.calls.at(-1);
  assert.deepEqual(search.body.request, { op: 'file_search', query: 'lib', limit: 120 });
  search.resolve(wsReply(search, { context: 'launch-scope', query: 'lib', entries: [] }));
  assert.equal(await fileRefresh, true);
  assert.equal(f.state.getContainer(files).navigator, before);
  assert.equal(f.state.getContainer(files).listings[''].path, '');
  assert.equal(f.state.getContainer(files).search.query, 'lib');
});

test('ordinary resource denial clears that resource while other scope documents and navigator state survive', async () => {
  const f = wsFixture(), owner = f.state.openContainer('files');
  const a = f.state.openFile(owner, 'private.rs'); await wsSettleFile(f, a);
  const b = f.state.openFile(owner, 'other.rs'); const other = await wsSettleFile(f, b, 'still readable');
  f.state.patchNavigator(owner, { query: 'keep', expanded: ['', 'src'], view: 'list' });
  const before = f.state.getContainer(owner).navigator;
  const reading = f.state.refreshDocument(a), denied = f.calls.at(-1);
  denied.reject(Object.assign(new Error('File not readable'), { status: 403, code: 'read_denied', source_id: 'surface-owner', scope_id: 'launch-scope' }));
  assert.equal(await reading, false);
  assert.equal(f.state.getDocument(a).data, null);
  assert.equal(f.state.getDocument(b).data, other);
  assert.equal(f.state.getContainer(owner).navigator, before);
  assert.equal(f.state.getContainer(owner).unavailable, false);

  const reads = f.calls.length;
  assert.equal(f.state.openFile(owner, 'other.rs'), b);
  assert.equal(f.state.openFile(owner, 'private.rs'), a);
  assert.equal(f.state.openFile(owner, 'private.rs'), a);
  assert.equal(f.calls.length, reads + 1, 'only the failed preview needs a new read');
  assert.deepEqual(f.calls.at(-1).body, denied.body);
  await wsSettleFile(f, a, 'replacement');
  assert.equal(f.state.getDocument(a).data.text, 'replacement');
});

test('identity grammar matches backend while readable unsupported Unix colon labels remain listable', async () => {
  const f = wsFixture();
  for (const source_id of ['white space', 'unicode-雪', 'slash/id', 'dot.id', 'newline\n']) {
    assert.throws(() => f.state.setSource(wsSource(source_id)), /Invalid/);
  }
  const owner = f.state.openContainer('files');
  const listing = f.state.loadNavigator(owner, { op: 'files', path: '' }), call = f.calls.at(-1);
  call.resolve(wsReply(call, { context: 'launch-scope', path: '', incomplete: false, entries: [
    { name: 'C:notes', path: 'C:notes', kind: 'file' },
    { name: 'C:symlink', path: 'C:symlink', kind: 'unsupported' },
  ] }));
  assert.equal(await listing, true);
  assert.equal(f.state.getContainer(owner).listings[''].entries[1].kind, 'unsupported');
});

const dockTicket = 'a'.repeat(64);
function dockFixture() {
  const calls = [], notifications = [], owner = { source_id: 'source-dock', scope_id: 'scope-dock', owner_epoch: 'owner-epoch' };
  const target = { source_id: owner.source_id, scope_id: owner.scope_id, path: 'src/hello.rs' };
  let document = { id: 'workspace-document-37', kind: 'file', containerId: 'container-one', target, data: { path: target.path, text: 'PRIVATE_FILE_CONTENT' }, pending: false, unavailable: false, error: '' };
  let registered = 0, statusCalls = 0, accepted = false, released = false;
  const window = { window_id: 'b'.repeat(64), window_proof: 'c'.repeat(64), ...owner };
  const receiver = { ...window, window_id: 'd'.repeat(64), window_proof: 'e'.repeat(64) };
  const api = async (path, body) => {
    calls.push({ path, body });
    if (path.endsWith('register')) return (++registered === 1 ? window : receiver);
    if (path.endsWith('prepare')) return { ticket: dockTicket, state: 'prepared' };
    if (path.endsWith('status')) return { state: ++statusCalls === 1 ? 'prepared' : 'accepted', document_id: document?.id };
    if (path.endsWith('release')) { released = true; return { state: 'released', document_id: document?.id }; }
    if (path.endsWith('cancel')) return { state: 'cancelled' };
    if (path.endsWith('decline')) return { state: 'declined' };
    if (path.endsWith('inspect')) return { kind: 'file', ...owner, path: target.path };
    if (path.endsWith('accept')) { accepted = true; return { state: 'accepted' }; }
    if (path.endsWith('heartbeat')) return { state: 'released' };
    throw Error('unknown mock API');
  };
  const views = {
    getDocument: id => document?.id === id ? document : null,
    openContainer: () => 'destination',
    openFile: (id, path) => {
      assert.equal(id, 'destination'); assert.equal(path, target.path);
      document = { id: 'receiver-file', containerId: 'destination', kind: 'file', target, data: null, pending: true, error: '', unavailable: false };
      return document.id;
    },
    closeDocument: id => { if (document?.id === id) document = null; notifications.push('closed-file'); },
    closeContainer: () => notifications.push('closed-container'),
  };
  const popup = { closed: false, close() { this.closed = true; }, opener: {}, location: { replace() {} } };
  const make = overrides => createDocumentDocking({
    api, views, currentOwner: () => owner, select: (...args) => notifications.push(['select', ...args]),
    close: id => { notifications.push(['release-document', id]); if (document?.id === id) document = null; },
    popup: () => popup, navigate: (p, ticket) => { assert.equal(p, popup); assert.equal(ticket, dockTicket); notifications.push('navigated'); },
    sleep: async () => {}, onProgress: (id, active) => notifications.push(['progress', id, active]),
    ...overrides,
  });
  return { api, calls, owner, target, window, receiver, views, popup, make, notifications,
    get document() { return document; }, setDocument: value => { document = value; },
    get accepted() { return accepted; }, get released() { return released; },
  };
}

test('docking ticket is removed from fragment before disclosure and never treated as a grant', () => {
  const changes = [], history = { replaceState: (...args) => changes.push(args) };
  assert.equal(takeDocumentDockTicket({ hash: '#aw-dock=' + dockTicket, pathname: '/', search: '' }, history), dockTicket);
  assert.deepEqual(changes, [[null, '', '/']]);
  assert.equal(takeDocumentDockTicket({ hash: '#aw-dock=broken', pathname: '/app', search: '?v=1' }, history), null);
  assert.deepEqual(changes.at(-1), [null, '', '/app?v=1']);
  assert.equal(takeDocumentDockTicket({ hash: '#unrelated' }, history), null);
  assert.equal(changes.length, 2);
});

test('owner-approved File handoff releases only after distinct receiver acceptance', async () => {
  const f = dockFixture();
  const result = await f.make().send('workspace-document-37');
  assert.equal(result, true);
  assert.equal(f.released, true);
  assert.equal(f.document, null);
  assert.deepEqual(f.notifications.slice(0, 2), [['progress', 'workspace-document-37', true], 'navigated']);
  assert.deepEqual(f.notifications.slice(-2), [['release-document', 'workspace-document-37'], ['progress', 'workspace-document-37', false]]);
  assert.deepEqual(f.calls.map(call => call.path), [
    '/api/dock/register', '/api/dock/prepare', '/api/dock/status', '/api/dock/status', '/api/dock/release',
  ]);
  const prepared = f.calls.find(call => call.path.endsWith('prepare')).body;
  assert.deepEqual(Object.keys(prepared).sort(), ['document_id', 'owner_epoch', 'path', 'scope_id', 'source_id', 'window_id', 'window_proof']);
  assert.equal(prepared.path, 'src/hello.rs');
  assert.ok(f.calls.every(call => !JSON.stringify(call).includes('PRIVATE_FILE_CONTENT')));
});

test('cancelled or blocked File popout keeps original view and cannot create authority', async () => {
  const f = dockFixture();
  await assert.rejects(f.make({ popup: () => null }).send('workspace-document-37'), /blocked/);
  assert.equal(f.calls.length, 0);
  const cancelled = f.make({ navigate: () => { f.popup.closed = true; } });
  await assert.rejects(cancelled.send('workspace-document-37'), /not accepted/);
  assert.equal(f.document.id, 'workspace-document-37');
  assert.equal(f.calls.at(-1).path, '/api/dock/cancel');
  assert.equal(f.released, false);
});

test('receiver rereads the original capability before acceptance without receiving plaintext in ticket', async () => {
  const f = dockFixture();
  // The receiver registered in its own window, independently of origin.
  const file = f.make({
    isRendered: () => Boolean(f.document?.data),
    sleep: async () => { if (f.document?.pending) f.setDocument({ ...f.document, pending: false, data: { path: f.target.path, text: 'AUTHORIZED_RECEIVER_BYTES' } }); },
  });
  const result = await file.receive(dockTicket);
  assert.deepEqual(result, { containerId: 'destination', documentId: 'receiver-file' });
  assert.equal(f.accepted, true);
  assert.equal(f.document.data.text, 'AUTHORIZED_RECEIVER_BYTES');
  assert.deepEqual(f.calls.map(call => call.path), ['/api/dock/register', '/api/dock/inspect', '/api/dock/accept', '/api/dock/heartbeat']);
  assert.equal(f.notifications.filter(event => event === 'closed-file').length, 0);
});

test('denied receiver and uncertain acceptance cannot be converted into a successful transfer', async () => {
  const denied = dockFixture();
  const receiver = denied.make({ sleep: async () => denied.setDocument({ ...denied.document, pending: false, error: 'scope_denied' }) });
  await assert.rejects(receiver.receive(dockTicket), /failed authorization/);
  assert.ok(denied.notifications.includes('closed-file'));
  assert.ok(denied.notifications.includes('closed-container'));
  assert.equal(denied.calls.some(call => call.path.endsWith('accept')), false);
  assert.equal(denied.calls.filter(call => call.path.endsWith('decline')).length, 1,
    'receiver reports a known failed read to original owner');
  const unknown = dockFixture();
  const uncertain = unknown.make({
    api: async (path, body) => path.endsWith('accept') ? Promise.reject(Error('response lost')) : unknown.api(path, body),
    isRendered: () => Boolean(unknown.document?.data),
    sleep: async () => unknown.setDocument({ ...unknown.document, pending: false, data: { text: 'fresh' } }),
  });
  await assert.rejects(uncertain.receive(dockTicket), /response lost/);
  assert.equal(unknown.document?.id, 'receiver-file', 'unknown commit retains exact already-authorized view for inspection');
  assert.equal(unknown.notifications.includes('closed-container'), false);
  assert.equal(unknown.calls.some(call => call.path.endsWith('decline')), false,
    'unknown acceptance cannot be falsely downgraded to a confirmed rejection');
  const revoked = dockFixture();
  let onDecline;
  const declining = new Promise(resolve => { onDecline = resolve; });
  const knownDenied = revoked.make({
    api: async (path, body) => {
      if (path.endsWith('accept')) throw Object.assign(Error('grant revoked'), { status: 403 });
      if (path.endsWith('decline')) await new Promise(resolve => onDecline(resolve));
      return revoked.api(path, body);
    },
    isRendered: () => Boolean(revoked.document?.data),
    sleep: async () => revoked.setDocument({ ...revoked.document, pending: false, data: { text: 'old' } }),
  });
  const rejection = assert.rejects(knownDenied.receive(dockTicket), /grant revoked/);
  const finishDecline = await Promise.race([declining, rejection]);
  try {
    assert.equal(revoked.document, null, 'confirmed denial must scrub the snapshot while decline is pending');
    assert.ok(revoked.notifications.includes('closed-container'), 'container cleanup cannot wait for decline');
  } finally {
    finishDecline?.();
    await rejection;
  }
  assert.equal(revoked.calls.some(call => call.path.endsWith('decline')), true);
  const wrongOwner = dockFixture();
  await assert.rejects(wrongOwner.make({ currentOwner: () => ({ ...wrongOwner.owner, owner_epoch: 'replaced' }) }).receive(dockTicket), /unavailable/);
  assert.equal(wrongOwner.notifications.length, 0);
});
