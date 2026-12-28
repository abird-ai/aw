import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { activityHistory, activityNowTools, activityPoint, activityPosition, activityState, toolCallNumbers, toolPresentation } from '../web/src/tool-presentation.js';
import { reviewToDocuments } from '../web/src/review.js';
import { sessionReport } from '../web/src/session-report.js';

test('dashboard uses one completed public report, never examples, partial lists or recovery text', () => {
  const answer = '## Summary\nReady for review.\n\n## Todo\n- [x] Read tests\n- [ ] Verify';
  const turn = { id: 1, outcome: 'completed', answer };
  const report = sessionReport([turn,
    { ...turn, id: 2, answer: '~~~markdown\n' + answer + '\n~~~' },
    { ...turn, id: 3, answer: answer + '\n  - [ ] Nested' },
    { ...turn, id: 4, needs_reconciliation: true },
    { ...turn, id: 5, outcome: 'failed' },
  ]);
  assert.equal(report.turn, turn);
  assert.equal(report.summary, 'Ready for review.');
  assert.equal(report.done, 1);
  assert.deepEqual(report.tasks[1], { done: false, label: 'Verify' });
  assert.equal(sessionReport([{ ...turn, prompt: answer, answer: '## Summary\nOne' },
    { ...turn, answer: '## Todo\n- [x] Two' }]), null);
  assert.equal(sessionReport([{ ...turn, answer: answer + '\n- [x] More'.repeat(127) }]), null);
  assert.equal(sessionReport([turn, ...Array(64).fill({ outcome: 'failed' })]), null);
});

const css = fs.readFileSync(new URL('../web/src/styles.css', import.meta.url), 'utf8');
const main = fs.readFileSync(new URL('../web/src/main.jsx', import.meta.url), 'utf8');
const terminals = fs.readFileSync(new URL('../web/src/terminal-layout.jsx', import.meta.url), 'utf8');

function tokens(selector) {
  const beginning=css.indexOf(selector + ' {');
  assert.ok(beginning>=0, 'missing '+selector);
  const body=css.slice(beginning+selector.length+2).split('}')[0];
  return Object.fromEntries([...body.matchAll(/--([a-z-]+):\s*(#[0-9a-f]{6});/g)]
    .map(match=>[match[1],match[2]]));
}
function luma(hex) {
  const channel=index=>parseInt(hex.slice(index,index+2),16)/255;
  const linear=value=>value<=.04045?value/12.92:((value+.055)/1.055)**2.4;
  return .2126*linear(channel(1))+.7152*linear(channel(3))+.0722*linear(channel(5));
}
function contrast(a,b) {
  const [high,low]=[luma(a),luma(b)].sort((x,y)=>y-x);
  return (high+.05)/(low+.05);
}

test('light/dark semantic metadata is readable on both page and Explorer', () => {
  for(const [name,vars] of [
    ['light',tokens(':root')],
    ['dark',tokens(':root[data-effective-theme="dark"]')],
  ]) {
    for(const [role,surface] of [
      ['faint','page'], ['faint','sidebar'], ['muted','page'],
      ['fg','page'], ['danger','page'], ['green-strong','page'],
    ]) {
      assert.ok(vars[role]&&vars[surface],name+' missing semantic '+role+'/'+surface);
      const value=contrast(vars[role],vars[surface]);
      assert.ok(value>=4.5,name+' '+role+' on '+surface+' contrast '+value.toFixed(3));
    }
    assert.notEqual(vars.danger,vars['green-strong']);
    assert.notEqual(vars.faint,vars.fg,'metadata still has a visual hierarchy');
  }
});

test('tool outcomes have explicit factual labels independent of color or symbols', () => {
  for(const status of ['failed','denied','interrupted']) {
    const view=toolPresentation({status});
    assert.deepEqual(view,{tone:'failure',symbol:'×',status});
  }
  assert.deepEqual(toolPresentation({status:'succeeded'}),
    {tone:'success',symbol:'✓',status:'succeeded'});
  for(const status of ['running','pending','unknown','cancelled']) {
    const view=toolPresentation({status});
    assert.equal(view.tone,'neutral');
    assert.equal(view.status,status);
    assert.ok(view.symbol);
  }
  assert.deepEqual(toolPresentation({status:'succeeded',output:{is_error:true}}),
    {tone:'failure',symbol:'×',status:'failed'},
    'negative output cannot be labelled a success');
  assert.equal(toolPresentation(null).status,'unknown');
  assert.deepEqual(toolPresentation({status:'SUCCESS',detail:'untrusted'}),
    {tone:'neutral',symbol:'?',status:'unknown'});
  assert.equal(toolPresentation({status:'X'.repeat(5_000)}).status,'unknown');
});

test('Now prioritizes attention and questions, respecting hidden tool details', () => {
  const running = { status: 'running', call: { name: 'bash' }, execution_site: 'builder' };
  const question = { status: 'running', effect: 'control', call: { id: 'q', name: 'ask_user', arguments: { wait_for: 'decision' } } };
  const pending = { tool_records: [running] };
  assert.equal(activityState({ pending }), 'Working');
  const now = () => activityState({ pending }, null, true);
  assert.equal(now(), 'Running bash · builder');
  pending.tool_records.push({ ...running });
  assert.equal(now(), '2 tool calls running');
  pending.tool_records.push(question);
  assert.equal(now(), 'Question pending');
  pending.approval = { call_id: 'write' };
  assert.equal(now(), 'Approval pending');
  assert.equal(activityState({ pending, needs_reconciliation: true }, null, true), 'Needs attention');
});

test('Now keeps active work and failures ahead of recent successes within the call limit', () => {
  const running = { status: 'running' };
  const failed = { status: 'succeeded', output: { is_error: true } };
  const recent = Array.from({ length: 20 }, (_, id) => ({ status: 'succeeded', call: { id: String(id) } }));
  const pending = { tool_records: [failed, ...recent] };
  assert.equal(activityState({ pending }), 'Working');
  assert.equal(activityState({ pending }, null, true), 'Working · 1 tool issue');
  assert.deepEqual(activityNowTools([running, ...pending.tool_records]), [running, failed, ...recent.slice(-14).reverse()]);
});

test('Activity follows an exact foreground call through refresh and settlement, never a reused call ID', () => {
  const tool = { call: { id: 'check', name: 'bash' }, status: 'running' };
  const pending = { run_id: 2, steer: { turn_id: 7, request_id: 'prompt' }, tool_records: [tool] };
  const snapshot = { instance: 'owner', saved: { session_id: 's', branch_id: 'main' }, pending,
    turns: [{ id: 2, tool_records: [tool] }] };
  const point = activityPoint(snapshot, pending, 'check');
  const failed = { ...tool, status: 'failed' };
  const updated = { ...snapshot, pending: { ...pending, tool_records: [failed] } };
  assert.deepEqual(activityPosition(updated, point), { index: 1, live: true });
  const next = { ...updated, pending: { ...pending, run_id: 3, steer: { turn_id: 8, request_id: 'next' } } };
  assert.equal(activityPosition(next, point), null);
  const recorded = { id: 7, outcome: 'completed', tool_records: [failed] };
  next.turns = [...next.turns, recorded];
  assert.deepEqual(activityPosition(next, point), { index: 1, live: false });
  assert.equal(activityPosition({ ...next, instance: 'other' }, point), null);
  assert.equal(activityPosition({ ...next, saved: { ...next.saved, branch_id: 'fork' } }, point), null);
  assert.equal(activityPosition({ ...next, turns: [recorded, recorded] }, point), null);
  const unlinked = { ...snapshot, pending: { ...pending, steer: null } };
  assert.equal(activityPosition(next, activityPoint(unlinked, unlinked.pending, 'check')), null);
});

test('Activity numbers calls in the complete turn and withholds ambiguous links even in Problems', () => {
  const first = { call: { id: 'a', name: 'bash' }, status: 'succeeded' };
  const failed = { ...first, status: 'failed' };
  const other = { ...failed, call: { ...first.call, id: 'b' } };
  const turn = { id: 4, tool_records: [first, failed, other] };
  const snapshot = { instance: 'owner', turns: [turn] };
  const [row] = activityHistory(snapshot.turns, true).rows;
  assert.deepEqual(row.tools, [failed, other]);
  const numbers = toolCallNumbers(row.turn.tool_records);
  assert.equal(numbers.get('a'), null);
  assert.equal(numbers.get('b'), 3);
  assert.equal(activityPosition(snapshot, activityPoint(snapshot, turn, 'a')), null);
  assert.deepEqual(activityPosition(snapshot, activityPoint(snapshot, turn, 'b')), { index: 0, live: false });
});

test('Activity filters bounded history without losing the turn that contained a tool error', () => {
  const failed = { status: 'succeeded', output: { is_error: true } };
  const ok = { status: 'succeeded' };
  const turns = [
    { outcome: 'failed' },
    { outcome: 'completed', tool_records: [...Array(140).fill(ok), failed] },
    { outcome: 'completed', tool_records: [ok] },
    { outcome: 'incomplete' },
  ];
  const history = activityHistory(turns, true);
  assert.equal(history.omitted, true);
  assert.deepEqual(history.rows.map(row => row.index), [3, 1]);
  assert.equal(history.rows[1].turn, turns[1]);
  assert.deepEqual(history.rows[1].tools, [failed]);
  assert.equal(activityHistory(Array(65).fill(turns[3])).rows.length, 64);
});

test('Review maps separated hunks to the exact old and new line numbers, including one-sided edits', () => {
  const pair = reviewToDocuments({ truncated: true, lines: [
    { kind: 'header', text: 'diff --git a/a b/a' },
    { kind: 'hunk', text: '@@ -0,0 +1 @@' },
    { kind: 'added', text: '+@@ literal', new: 1 },
    { kind: 'hunk', text: '@@ -80,2 +81 @@' },
    { kind: 'context', text: ' carried', old: 80, new: 81 },
    { kind: 'removed', text: '-gone', old: 81 },
  ] });
  assert.deepEqual(pair.summary.hunks.map(h => [h.before, h.after]), [[null, 1], [2, 3]]);
  assert.deepEqual(pair.oldLines, [null, 80, 81]);
  assert.deepEqual(pair.newLines, [1, null, 81]);
  assert.equal(pair.after, '@@ literal\n⋯\ncarried');
  assert.equal(pair.summary.truncated, true);
  assert.equal(pair.summary.added, 1);
  assert.equal(pair.summary.removed, 1);
});

test('compact tool visuals preserve words, no color-only result or unbounded unknown', () => {
  assert.match(css,/\.tool-row\.failure\s*\{\s*--tool-tone:\s*var\(--tool-failure\)/);
  assert.match(css,/\.tool-row\.success\s*\{\s*--tool-tone:\s*var\(--tool-success\)/);
  assert.match(css,/\.doc-tab\.active\s*\{[\s\S]*?background:\s*var\(--tab-active\)/);
  assert.match(css,/\.tab-strip\s*\{[\s\S]*?overflow-x:\s*auto/);
  assert.match(css,/\.code-diff\s+\.cm-mergeView/);
});

test('Code review is a Dashboard preset over the current conversation, not another tab or writer', () => {
  assert.doesNotMatch(main, /review-layout|build-layout|Message Agent in Review/);
  assert.match(main, /Dashboard · Code review/);
  assert.match(main, /showDashboard\(null, "code-review"\)/);
  assert.match(main, /<CodeReviewPanes active=\{codeReview\(\)\}/);
});

test('Terminals opens on demand, independent of the active Files/Git target', () => {
  assert.match(main, /workspaceLocalSource\(\)\?\.terminals/);
  assert.match(main, /function showTerminals\(\)[\s\S]*?if \(!terminalsEnabled\(\)\) return false;[\s\S]*?upsertTab\(\{ id: "terminals"/);
  assert.match(main, /<TerminalGrid .*enabled=\{terminalsEnabled\}/);
  assert.match(terminals,/class="[^"]*terminals-start[^"]*"[\s\S]*?onClick=\{\(\) => void start\(\)\}/);
  assert.match(terminals,/class="[^"]*terminals-add[^"]*"[\s\S]*?onClick=\{\(\) => void start\(\)\}/);
  assert.doesNotMatch(terminals,/createEffect\([\s\S]{0,220}?terminal_start/,
    'reactive presentation must not start a terminal');
});

test('ActiveTarget retargets only follower Workspace reads while breakout becomes an exact-source pin', () => {
  assert.match(main,/api\("\/api\/workspace\/target\/capabilities",\s*\{\s*target_id:\s*target\.id\s*\}/);
  assert.match(main,/api\("\/api\/workspace\/target\/action",\s*\{\s*target_id:\s*targetId,\s*command:\s*body\s*\}/);
  assert.match(main,/function installWorkspaceSource\([\s\S]*?followerSnapshot\(\)/);
  assert.match(main,/function workspacePin\(\)[\s\S]*?workspaceReaderFor\(mode, target\)[\s\S]*?workspace-pin:/);
  assert.match(main,/if \(!document\.delegated && !document\.pinned\)[\s\S]*?workspaceViews\.pinDocument\(id, reader, authorityKey\)/);
  assert.match(main,/workspaceViews\.unpinDocument\(id\)/);
  assert.match(main,/workspace-target-switch/);
  assert.doesNotMatch(main,/selectWorkspaceTarget[\s\S]{0,1600}?openSession\(/,
    'target selection must not retarget the Agent Session');
  assert.doesNotMatch(main,/selectWorkspaceTarget[\s\S]{0,1600}?terminal_(?:start|claim|input)/,
    'target selection must not take PTY effects');
});

test('terminal pane visibility is separate from retained input ownership', () => {
  assert.match(terminals,/if \(!id \|\| \(!active\(\) && !controlled\(\)\)\) return/);
  assert.match(terminals,/if \(\(active\(\) \|\| controlled\(\)\) && terminalId\(\)\) void refreshScreen\(\)/);
  assert.match(terminals,/disabled=\{controlled\(\)\}[\s\S]*?Release input before switching terminals/);
  assert.match(terminals,/toggleMax=\{\(\) => setMaximizedId\(maximized\(\) \? null : id\)\}/);
  assert.match(css,/\.terminals-grid\.max-terminal\s*\{[\s\S]*?grid-template-columns:\s*minmax\(0, 1fr\)/);
});
