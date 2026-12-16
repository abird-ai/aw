"""Offline process test: python3 test_stdio.py --aw /path/to/aw --client /path/to/example

Default: lose the real creation reply. Add --deliver to exercise normal send output
instead. Each run starts with empty State and makes exactly one loopback inference.
"""
import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import signal
import subprocess as sp
import sys
import tempfile
import threading
import time


KEY, TEXT = "stdio-original-key", "stdio fixture submission"
URI = "aw://origin/agent"


def wait_for(path):
    until = time.monotonic() + 10
    while not path.exists():
        assert time.monotonic() < until, f'timed out waiting for {path.name}'
        time.sleep(.02)


class Provider(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers['Content-Length']))
        self.server.posts.append((self.path, json.loads(body)))
        self.server.dispatched.touch()
        if self.server.gate:
            wait_for(self.server.gate)
        data = (b'data: {"choices":[{"index":0,"delta":{"content":"fixture answer"}}]}\n\n'
                b'data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}\n\n'
                b'data: [DONE]\n\n')
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def relay(aw, directory, target, drop):
    """Lockstep stdio tap for this sequential client; never originates a request/reply."""
    root = Path(directory)
    args = sys.argv[1:]
    for flag, value in target.items():
        assert args.count(flag) == 1 and args[args.index(flag) + 1] == value, (flag, args)
    with (root / 'wire').open('a', buffering=1) as wire, sp.Popen(
            [aw, *args], stdin=sp.PIPE, stdout=sp.PIPE) as host:
        for line in sys.stdin.buffer:
            q = json.loads(line)
            print(json.dumps(q), file=wire)
            host.stdin.write(line)
            host.stdin.flush()
            if 'id' not in q:
                continue
            for reply in host.stdout:
                r = json.loads(reply)
                matched = r.get('id') == q['id'] and ('result' in r or 'error' in r)
                if matched and q['method'] == 'tools/list' and target['--mcp-profile'] == 'inspect':
                    names = {item['name'] for item in r['result']['tools']}
                    assert {'aw_agents_get', 'aw_operations_get', 'aw_jobs_get'} <= names
                    assert not names & {'aw_agents_send', 'aw_jobs_list', 'aw_jobs_read',
                                        'aw_agents_create', 'aw_harnesses_activate'}
                if matched and q.get('params', {}).get('name') == 'aw_agents_send':
                    seed = r['result']
                    assert seed['resultType'] == 'task' and seed['taskId'], r
                    # Don't race disconnect against the first Queue claim: a Pending
                    # input has no obligation to run merely because a client reconnects.
                    wait_for(root / 'dispatched')
                    (root / 'seed').write_text(json.dumps(seed))
                    if drop:
                        return  # close AW stdin and join it; client sees EOF, not the seed
                if matched and (q['method'] == 'tasks/get' or q.get('params', {}).get('name') == 'aw_operations_get'):
                    (root / 'snapshot').write_text(json.dumps(r['result']))
                    if not drop and r['result'].get('status') == 'working':
                        (root / 'release').touch()  # last budgeted poll already observed working
                sys.stdout.buffer.write(reply)
                sys.stdout.buffer.flush()
                if matched:
                    break
            else:
                raise RuntimeError('AW closed stdout before answering')


def exercise(root, aw, client, http, deliver):
    url = f'http://127.0.0.1:{http.server_port}/v1'
    state = str(root / 'store')
    env = {k: str(root / k) for k in ('HOME', 'XDG_CONFIG_HOME', 'XDG_STATE_HOME',
                                      'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR', 'TMPDIR')}
    for path in env.values():
        Path(path).mkdir(mode=0o700)
    env.update(AW_PROFILE='llama', AW_MODEL='fixture', AW_BASE_URL=url)

    def run(*command, success=True):
        with sp.Popen(command, env=env, cwd=root, stdin=sp.DEVNULL, stdout=sp.PIPE,
                      stderr=sp.PIPE, text=True, start_new_session=True) as proc:
            try:
                out, err = proc.communicate(timeout=30)
            except sp.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
                raise
        assert (proc.returncode == 0) == success, (command, proc.returncode, out, err)
        return out

    def origin(*selector):
        args = ['mcp', 'serve', '--stdio', '--mcp-profile', 'inspect', '--state-dir', state, *selector]
        opts = [x for k in env for x in ('--mcp-pass-env', f'f={k}')]
        opts += [x for a in args for x in ('--mcp-arg', f'f={a}')]
        row, = json.loads(run(aw, 'mcp', '--output-json', '--mcp-stdio', f'f={aw}',
                              *opts, 'read', 'f', URI))
        view = json.loads(row['text'])
        assert row['uri'] == URI and view['admission'] == 'open' and view['permissions']['submit']
        return view['agent_ref']

    primary = origin()  # legacy selector-free startup creates the sole Session
    session_args = ['--state-dir', state, '--output-json']
    session, = json.loads(run(aw, 'session', 'list', *session_args))
    sid = session['id']
    branch = json.loads(run(aw, 'session', 'fork', sid, 'alternate', *session_args))['branch']
    bid = branch['id']
    agent = origin('--session-id', sid, '--session-branch', bid)
    assert branch['session_id'] == sid and agent != primary
    assert origin('--agent-ref', agent) == agent
    serve = [aw, 'mcp', 'serve', '--stdio', '--agent-ref', agent]
    absent = root / 'absent'
    run(*serve, '--state-dir', absent, '--mcp-profile', 'work', success=False)
    assert not absent.exists()
    run(*serve, '--state-dir', state, success=False)  # no implicit Work for canonical selection
    for conflict in (['--session-branch', 'main'], ['--session-id', sid], ['--session-resume'],
                     ['--tools-mode', 'read-only'], ['--agent-system', 'changed']):
        run(*serve, '--state-dir', state, '--mcp-profile', 'inspect', *conflict, success=False)
    assert len(json.loads(run(aw, 'session', 'list', *session_args))) == 1
    assert not http.posts

    shim = root / 'aw-tap'
    script = str(Path(__file__).resolve())

    def invoke(*args, success=True, polls=5, selected=agent):
        # Also recover a pre-cutover submission made with the original private pair.
        legacy = deliver and args[0] == 'send'
        selector = ['--session-id', sid, '--branch-id', bid] if legacy else ['--agent-ref', selected]
        target = {'--state-dir': state, '--provider-base-url': url,
                  '--mcp-profile': 'inspect' if args[0] == 'recover' else 'tasks'}
        if legacy:
            target.update({'--session-id': sid, '--session-branch': bid})
        else:
            target['--agent-ref'] = selected
        shim.write_text(f'#!{sys.executable}\nimport runpy\nrunpy.run_path({script!r})["relay"]'
                        f'({str(aw)!r}, {str(root)!r}, {target!r}, {not deliver!r})\n')
        shim.chmod(0o700)
        wire = root / 'wire'
        wire.write_text('')
        (root / 'snapshot').unlink(missing_ok=True)
        out = run(client, '--aw', shim, '--state-dir', state, *selector,
                  '--provider-profile', 'llama', '--model-id', 'fixture', '--provider-base-url', url,
                  '--max-polls', str(polls), *args, success=success)
        requests = [json.loads(line) for line in wire.read_text().splitlines()]
        calls = [(q['method'], q.get('params', {})) for q in requests if q['method'] not in
                 ('server/discover', 'tools/list', 'ping', 'notifications/initialized')]
        return [json.loads(line) for line in out.splitlines()], calls

    events, calls = invoke('send', '--agent', agent, '--key', KEY, '--text', TEXT, success=deliver, polls=1)
    seed = json.loads((root / 'seed').read_text())  # observer only; never passed to recover
    handle = seed['taskId']
    assert calls[0][0] == 'tools/call' and calls[0][1]['name'] == 'aw_agents_send', calls
    assert calls[0][1]['arguments'] == {'operation_key': KEY, 'agent_ref': agent, 'text': TEXT}
    if deliver:
        assert events[0] == dict(event='submitted', operation_key=KEY, task_id=handle, status=seed['status'])
        assert len(calls) == 2 and calls[1][0] == 'tasks/get' and calls[1][1]['taskId'] == handle, calls
        _, observation, limit = events
        assert (observation['event'], observation['task_id'], observation['status']) == ('observation', handle, 'working')
        assert limit == dict(event='poll_limit', task_id=handle, polls=1), limit
    else:
        assert not events and len(calls) == 1, (events, calls)

    def recover(key, selected=agent):
        rows, calls = invoke('recover', '--agent', agent, '--key', key, selected=selected)
        ((method, params),) = calls  # one lookup, no send, cancel, or task read
        assert (method, params['name'], params['arguments']) == (
            'tools/call', 'aw_operations_get', {'operation_key': key}), calls
        row, = rows
        lookup = json.loads((root / 'snapshot').read_text())['structuredContent']
        assert lookup['operation_key'] == key
        op = lookup['operation']
        if op is not None:
            assert op['method'] == 'agents.send' and op['value']['agent_ref'] == agent, op
        expected = op['value']['receipt'] if op is not None else None
        assert row == dict(event='recovery', operation_key=key, agent_ref=agent, receipt=expected), row
        return row['receipt']

    assert recover(KEY, primary) is None  # the same target is not the original origin
    receipt = recover(KEY)
    assert receipt['request_id'] and recover('stdio-no-such-key') is None
    rows, calls = invoke('poll', '--task-id', handle)
    assert calls and all(m == 'tasks/get' and p['taskId'] == handle for m, p in calls), calls
    assert len(rows) == len(calls) and all(r['event'] == 'observation' and r['task_id'] == handle for r in rows), rows
    last = rows[-1]
    assert last['status'] == 'completed' and last['receipt']['state'] == 'settled', last
    detail = json.loads((root / 'snapshot').read_text())
    assert detail['taskId'] == handle and last['receipt'] == detail['result']['structuredContent'], detail
    assert last['receipt']['request_id'] == receipt['request_id'], (last, receipt)
    (path, body), = http.posts
    assert path == '/v1/chat/completions' and body['model'] == 'fixture' and TEXT in json.dumps(body['messages'])


if __name__ == '__main__':
    if not __debug__:
        sys.exit('Run without -O; this test uses assertions.')
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--aw', type=Path, required=True)
    p.add_argument('--client', type=Path, required=True)
    p.add_argument('--deliver', action='store_true', help='deliver rather than drop the creation reply')
    opt = p.parse_args()
    with tempfile.TemporaryDirectory() as directory, HTTPServer(('127.0.0.1', 0), Provider) as http:
        root = Path(directory).resolve()
        http.posts, http.dispatched = [], root / 'dispatched'
        http.gate = root / 'release' if opt.deliver else None
        threading.Thread(target=http.serve_forever, daemon=True).start()
        try:
            exercise(root, opt.aw.resolve(strict=True), opt.client.resolve(strict=True), http, opt.deliver)
        finally:
            http.shutdown()
    print('ok: one submission, one fixture inference; original receipt and opaque handle verified')
