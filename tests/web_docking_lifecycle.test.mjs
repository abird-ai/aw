import test from 'node:test';
import assert from 'node:assert/strict';
import { createDocumentDocking } from '../web/src/document-docking.js';

const ticket = 'f'.repeat(64);
const owner = Object.freeze({
  source_id: 'owner-source', scope_id: 'original-root', owner_epoch: 'owner-instance',
});
const snapshot = Object.freeze({ kind: 'file', text: 'synthetic content never transferred' });
const target = Object.freeze({ source_id: owner.source_id, scope_id: owner.scope_id, path: 'fixture.rs' });
const later = () => new Promise(resolve => setImmediate(resolve));

function caseOwner({ crashAfterAccept = false, loseReleaseResponse = false, inspect, ttl = 90_000 } = {}) {
  let state = 'prepared', confirmationRequested = false, confirmed = false;
  let retired = false, registered = 0, released = false, sourceClosed = false;
  let original = { id: 'workspace-document-1', containerId: 'original-file-view',
    kind: 'file', target, data: snapshot, pending: false, error: '', unavailable: false };
  let receiving = null, receiverTask;
  const calls = [], notices = [];
  const credentials = registered => ({
    ...owner, window_id: (registered === 1 ? 'b' : 'd').repeat(64),
    window_proof: (registered === 1 ? 'c' : 'e').repeat(64),
  });
  async function api(route, body) {
    calls.push({ route, body });
    if (route.endsWith('register')) return credentials(++registered);
    if (route.endsWith('prepare')) return { state: 'prepared', ticket, expires_in_ms: ttl };
    if (route.endsWith('inspect')) return { kind: 'file', ...owner, path: target.path };
    if (route.endsWith('accept')) {
      if (state !== 'prepared' || retired) throw Object.assign(Error('not available'), { status: 409 });
      state = 'accepted';
      return { state };
    }
    if (route.endsWith('confirm')) {
      assert.equal(state, 'accepted', 'confirmation requires prior receiver acceptance');
      confirmationRequested = true;
      return { state: 'confirming' };
    }
    if (route.endsWith('heartbeat')) {
      if (crashAfterAccept && !retired) {
        retired = true;
        throw Error('receiver page was closed before confirmation');
      }
      if (retired) throw Object.assign(Error('retired'), { status: 403 });
      if (state === 'released') return { state: 'released' };
      if (confirmationRequested) confirmed = true;
      return { state: confirmed ? 'accepted' : 'confirming' };
    }
    if (route.endsWith('status')) {
      if (released && inspect) return inspect();
      if (retired) return { state: 'receiver_unavailable', document_id: original?.id || 'workspace-document-1' };
      if (state === 'prepared') return { state, document_id: original.id };
      return { state: state === 'released' ? 'released' : (confirmed ? 'accepted' : 'confirming'),
        document_id: original?.id || 'workspace-document-1' };
    }
    if (route.endsWith('release')) {
      if (!confirmed || retired || state !== 'accepted') throw Object.assign(Error('missing recent ACK'), { status: 409 });
      state = 'released'; released = true;
      if (loseReleaseResponse) throw Error('HTTP release response lost: ' + body.window_proof);
      return { state: 'released', document_id: original.id };
    }
    if (route.endsWith('retire')) { retired = true; return { state: 'retired' }; }
    if (route.endsWith('decline')) { state = 'declined'; return { state: 'declined' }; }
    if (route.endsWith('cancel')) {
      if (state !== 'prepared') throw Object.assign(Error('accepted receipt cannot roll back'), { status: 409 });
      state = 'cancelled';
      return { state: 'cancelled' };
    }
    throw Error('Unexpected docking route ' + route);
  }
  const originalViews = { getDocument: id => id === original?.id ? original : null };
  const receivingViews = {
    getDocument: id => id === receiving?.id ? receiving : null,
    openContainer: kind => { assert.equal(kind, 'files'); return 'receiver-files'; },
    openFile: (_container, path) => {
      assert.equal(path, target.path);
      receiving = { id: 'receiver-document-1', containerId: 'receiver-files', kind: 'file',
        target, data: null, pending: true, unavailable: false, error: '' };
      return receiving.id;
    },
    closeDocument: () => { receiving = null; }, closeContainer: () => {},
  };
  const receiver = createDocumentDocking({
    api, views: receivingViews, currentOwner: () => owner, select: () => {},
    close: () => {}, popup: () => ({}),
    sleep: async () => {
      if (receiving?.pending) receiving = { ...receiving, pending: false, data: snapshot };
      await later();
    },
    isRendered: () => true,
    retireWindow: body => { void api('/api/dock/retire', body); },
  });
  const source = createDocumentDocking({
    api, views: originalViews, currentOwner: () => owner, select: () => {},
    onRecovery: status => notices.push(status),
    close: id => {
      assert.equal(id, original.id);
      assert.equal(state, 'released');
      sourceClosed = true; original = null;
    },
    popup: () => ({ closed: false }),
    navigate: () => {
      receiverTask = receiver.receive(ticket);
      receiverTask.catch(() => {}); // separately awaited by the test
    },
    sleep: later,
    isRendered: () => true,
  });
  return {
    source, receiver, api, calls, notices,
    replaceDocument() { original = { ...original }; },
    get receiverTask() { return receiverTask; },
    get original() { return original; },
    get received() { return receiving; },
    get state() { return state; },
    get confirmed() { return confirmed; },
    get released() { return released; },
    get sourceClosed() { return sourceClosed; },
  };
}

test('fresh two-party confirmation follows accept and precedes single source release', async () => {
  const t = caseOwner();
  assert.equal(await t.source.send('workspace-document-1'), true);
  assert.deepEqual(await t.receiverTask, {
    containerId: 'receiver-files', documentId: 'receiver-document-1',
  });
  assert.equal(t.sourceClosed, true);
  assert.equal(t.original, null);
  assert.equal(t.received.data, snapshot);
  const events = t.calls.map(x => x.route);
  const position = route => events.indexOf('/api/dock/' + route);
  assert.ok(position('accept') < position('confirm'));
  assert.ok(position('heartbeat') < position('confirm'),
    'pre-challenge heartbeat is harmless and carries no release permission');
  assert.ok(events.lastIndexOf('/api/dock/heartbeat') > position('confirm'),
    'a separate post-challenge heartbeat must precede release');
  assert.ok(position('heartbeat') < position('release'));
  assert.equal(events.filter(e => e === '/api/dock/release').length, 1);
  assert.ok(t.calls.every(x => !JSON.stringify(x).includes(snapshot.text)));
});

test('receiver crash after accept but before live confirmation keeps original document', async () => {
  const t = caseOwner({ crashAfterAccept: true });
  await assert.rejects(t.source.send('workspace-document-1'), /Handoff not accepted/);
  await assert.rejects(t.receiverTask, /receiver page was closed/);
  assert.equal(t.state, 'accepted', 'the owner can remember the unknown acceptance');
  assert.equal(t.original?.data, snapshot);
  assert.equal(t.sourceClosed, false);
  assert.equal(t.released, false);
  assert.ok(t.calls.some(x => x.route.endsWith('heartbeat')), 'receiver stopped before fresh proof');
  // A crash can occur before the origin even observes Accepted. That is still
  // a safe denial, not proof that the origin had time to send Confirm.
  assert.ok(!t.calls.some(x => x.route.endsWith('release')));
});

test('ambiguous origin release response never destroys the original tab or duplicates effects', async () => {
  const t = caseOwner({ loseReleaseResponse: true });
  const id = t.original.id;
  await assert.rejects(t.source.send(id), error => /response lost/.test(error.message)
    && !error.message.includes('c'.repeat(64)));
  assert.deepEqual(await t.receiverTask, {
    containerId: 'receiver-files', documentId: 'receiver-document-1',
  });
  assert.equal(t.state, 'released', 'owner committed release despite lost reply');
  assert.equal(t.sourceClosed, false, 'client cannot assume success without exact response');
  assert.equal(t.original.data, snapshot);
  assert.equal(t.released, true);
  assert.deepEqual(t.notices, [{ documentId: id, state: 'unknown', checking: false }]);
  const release = t.calls.find(x => x.route.endsWith('/release'));
  assert.equal(await t.source.checkRelease('another-document'), null);
  assert.equal(await t.source.checkRelease(id), 'released');
  assert.equal(await t.source.checkRelease(id), null);
  assert.deepEqual(t.calls.slice(t.calls.indexOf(release) + 1).filter(x => !x.route.endsWith('/heartbeat')),
    [{ route: '/api/dock/status', body: release.body }]);
  assert.deepEqual(t.notices.at(-1), { documentId: id, state: 'released', checking: false });
  assert.equal(t.sourceClosed, false, 'even a recovered release cannot close the tab');
  t.source.dismissRelease();
  assert.equal(t.notices.at(-1), null);
});

test('checks require exact status, never retry effects, and retire lost authority', async () => {
  const id = 'workspace-document-1';
  const replies = [
    { state: 'released', document_id: 'other' }, { state: 'accepted', document_id: id },
    new Error(ticket), Object.assign(new Error(ticket), { status: 404 }),
  ];
  const t = caseOwner({ loseReleaseResponse: true, inspect() {
    const reply = replies.shift();
    if (reply instanceof Error) throw reply;
    return reply;
  } });
  await assert.rejects(t.source.send(id), /response lost/);
  await t.receiverTask;
  const start = t.calls.length;
  for (const expected of ['unknown', 'pending', 'unknown', 'unavailable', null]) {
    assert.equal(await t.source.checkRelease(id), expected);
  }
  assert.deepEqual(t.calls.slice(start).map(x => x.route), Array(4).fill('/api/dock/status'));
  assert.equal(t.notices.at(-1).state, 'unavailable');
  assert.ok(!JSON.stringify(t.notices).includes(ticket));
  assert.equal(t.original.data, snapshot);
});

test('delayed status cannot cross document replacement, logout or the original deadline', async context => {
  let now = Date.now();
  context.mock.method(Date, 'now', () => now);
  for (const change of ['replace', 'logout', 'expiry']) {
    const held = Promise.withResolvers();
    const t = caseOwner({ loseReleaseResponse: true, inspect: () => held.promise, ttl: 5_000 });
    const id = t.original.id;
    await assert.rejects(t.source.send(id), /response lost/);
    await t.receiverTask;
    const checking = t.source.checkRelease(id);
    const count = t.calls.length;
    assert.equal(t.notices.at(-1).checking, true);
    assert.equal(await t.source.checkRelease(id), null, 'no concurrent lookups');
    if (change === 'replace') t.replaceDocument();
    else if (change === 'logout') t.source.reset();
    else now += 5_000;
    held.resolve({ state: 'released', document_id: id });
    assert.equal(await checking, null);
    assert.equal(await t.source.checkRelease(id), null);
    assert.equal(t.notices.at(-1)?.state, change === 'expiry' ? 'unavailable' : undefined);
    assert.equal(t.calls.length, count);
    assert.equal(t.original.data, snapshot);
    t.source.dispose();
  }
});
