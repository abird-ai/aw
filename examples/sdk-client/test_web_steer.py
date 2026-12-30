"""Qualify same-Turn web steering with a running Process, lost reply and cold receipt lookup."""
import argparse
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import HTTPServer
import json
from pathlib import Path
import re
import secrets
import socket
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlsplit
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner


STEER = "Include the workspace marker in the final answer."
PROMPT = "Run the workspace worker and report its result."


class CodingProvider(Provider):
    def respond(self, request, number):
        self.server.transcript.append(request["messages"])
        if number == 1:
            self.completion(tool=("bash", {"command": "sh worker.sh", "timeout_secs": 40}))
            return
        messages = request["messages"]
        output = " ".join(str(m.get("content")) for m in messages if m["role"] == "tool")
        match = re.search(r"AW-MARKER-[0-9a-f]{24}", output)
        self.completion(answer=match.group() if match else "Worker output missing.")


class BrowserClient:
    def __init__(self, origin):
        self.origin = origin
        self.cookie = None

    def api(self, path, data=None, *, status=200, drop_reply=False):
        peer = HTTPConnection(urlsplit(self.origin).netloc, timeout=8)
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        if self.cookie:
            headers["Cookie"] = self.cookie
        try:
            peer.request("GET" if data is None else "POST", "/api/" + path,
                         body=None if data is None else json.dumps(data).encode(), headers=headers)
            if drop_reply:
                # Wait for the server to start replying, then close without consuming its response.
                assert peer.sock.recv(1, socket.MSG_PEEK), "owner closed before replying"
                return
            response = peer.getresponse()
            if path == "pair" and response.status == 200:
                self.cookie = response.getheader("Set-Cookie").split(";", 1)[0]
            body = response.read()
            assert response.status == status, (path, response.status, body[:1200])
            if response.getheader("Content-Disposition") == "attachment":
                return body
            return json.loads(body)
        finally:
            peer.close()


@contextmanager
def web_server(root, aw, provider, env, *, session_id=None, tools_allow="bash", single_user=False,
               profile="llama", extra_args=(), workspace=None, socket_path=None):
    workspace = root if workspace is None else workspace
    log = root / "owner-log"
    if single_user:
        args = [aw, "web"]
    else:
        base = f"http://127.0.0.1:{provider.server_port}" + ("" if profile == "ollama" else "/v1")
        args = [aw, "agent", "--web-serve", "--web-allow-tools", "--server-control",
                "--server-control-turns", "--server-control-writes", "none", "--server-socket", socket_path or root / "owner.sock",
                "--provider-profile", profile, "--provider-base-url", base,
                "--model-id", "fixture"]
    args.extend(["--web-listen", "127.0.0.1:0", "--state-dir", root / "state", "--workspace-directory", workspace,
                 "--tools-root", workspace])
    if not single_user:
        args.extend(["--tools-mode", "full", "--tools-allow", tools_allow])
    args.extend(extra_args)
    if session_id is not None:
        args.extend(["--session-id", session_id])
    with log.open("wb") as stderr, subprocess.Popen(
            args, cwd=root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=stderr) as owner:
        try:
            def bootstrap():
                diagnostic = log.read_text(errors="replace")
                if owner.poll() is not None:
                    raise RuntimeError(re.sub(r"(Pairing code[^\n]*: )\S+", r"\1<redacted>", diagnostic))
                address = re.search(r"aw web: (http://127\.0\.0\.1:\d+)", diagnostic)
                pairing = re.search(r"Pairing code [^\n]*: ([^\s]+)", diagnostic)
                if address and (single_user or pairing):
                    return address.group(1), pairing.group(1) if pairing else None
                return None

            origin, code = until(bootstrap, "web owner startup")
            yield owner, origin, code
        finally:
            stop_owner(owner)


@contextmanager
def BrowserOwner(root, aw, provider, env, *, on_start=None, **options):
    with web_server(root, aw, provider, env, **options) as (owner, origin, code):
        client = BrowserClient(origin)
        if code:
            client.api("pair", {"code": code})
        if on_start:
            on_start(owner)
        yield client


def until(read, purpose, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = read()
        if value:
            return value
        time.sleep(.05)
    raise TimeoutError(purpose)


def workspace(root):
    marker = "AW-MARKER-" + secrets.token_hex(12)
    (root / "marker").write_text(marker + "\n")
    (root / "worker.sh").write_text(
        "set -eu\nprintf run >>tool-started\n"
        "while [ ! -f release-tool ]; do sleep 0.1; done\ncat marker\n")
    return marker


def native_command(root, aw, env, instance, command, *, status=200, drop_reply=False):
    result = subprocess.run(
        [aw, "attach", "--server-socket", root / "owner.sock", "--attach-command"],
        input=json.dumps({"expected_instance": instance, "command": command}).encode(),
        cwd=root, env=env, capture_output=True, timeout=15)
    if status != 200:
        assert result.returncode and f"owner rejected request ({status})" in result.stderr.decode(errors="replace"), result.stderr
        return None
    assert not result.returncode, result.stderr.decode(errors="replace")
    return None if drop_reply else json.loads(result.stdout)


def composer_api(root, aw, env, native):
    def action(client, path, data, **options):
        if native:
            return native_command(root, aw, env, client.api("session")["instance"],
                                  {"op": path.rsplit("/", 1)[-1], **data}, **options)
        return client.api(path, data, **options)
    return action


def exercise(root, aw, provider, native=False):
    env = owner_env(root)
    if native:
        # The original Tool Turn consumes both starts. Inspect the hold after reopen.
        config = Path(env["XDG_CONFIG_HOME"]) / "abird/aw/config.toml"
        config.parent.mkdir(mode=0o700, parents=True)
        # The shared ceiling binds too, but neither interface may reveal its balance.
        config.write_text('[[chat_budget]]\nscope = "store"\nattempts = 5\n'
                          '[[chat_budget]]\nscope = "session"\nattempts = 2\nperiod = "total"\n')
        config.chmod(0o600)
    marker = workspace(root)
    request_id, key = str(uuid4()), str(uuid4())
    ids = {"request_id": request_id, "key": key}
    inspect = {"action": "inspect", **ids}

    action = composer_api(root, aw, env, native)

    def steer(client, data, **options):
        return action(client, "prompts/steer", data, **options)

    with BrowserOwner(root, aw, provider, env) as client:
        snap = client.api("session")
        command = {"request_id": request_id, "expected_revision": snap["revision"], "prompt": PROMPT,
                   "session_id": snap["saved"]["session_id"], "branch_id": snap["saved"]["branch_id"]}
        accepted = client.api("prompts", command, status=202)
        try:
            def running_tool():
                snap = client.api("session")
                if snap["pending"] is None:
                    raise AssertionError(("Turn ended before the Process started", snap["last_error"],
                                          [(t["outcome"], t["answer"]) for t in snap["turns"]]))
                return snap["pending"] if (root / "tool-started").exists() else None

            pending = until(running_tool, "real foreground Process to start")
            target = pending["steer"]
            assert target["request_id"] == request_id and pending["run_id"] == accepted["run_id"]
            lookup = {"request_id": request_id}
            receipt = client.api("prompts/receipt", lookup)["receipt"]
            assert receipt["input_id"] and receipt["turn_id"] == target["turn_id"], receipt
            status = steer(client, inspect)
            assert status["add"] is None and status["send"] is None and status["delivery"] is None, status
            send = {**ids, **target, "action": "send", "expected_instance": snap["instance"],
                    "run_id": pending["run_id"], "inputs_revision": status["inputs_revision"], "text": STEER}
            steer(client, {**send, "turn_id": target["turn_id"] + 1}, status=409)
            steer(client, {**send, "expected_instance": "old-owner"}, status=409)
            assert steer(client, inspect)["add"] is None
            steer(client, send, drop_reply=True)

            def accepted_steer():
                found = steer(client, inspect)
                return found if found["delivery"] == "accepted" else None

            ack = until(accepted_steer, "lost steer reply to become observable")
            origin = ack["send"]["agent_ref"]
            turn_ref = f"{origin}/t:{target['turn_id']}"
            mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", root / "owner.sock",
                   origin, "--mcp-turn", turn_ref]

            def observe_turn():
                with mcp_connection(mcp, root, env) as (call, _, _):
                    result = call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": turn_ref}})
                    job = result["result"]["structuredContent"]["value"]["job"]
                    assert job["execution_ref"] == turn_ref
                    return job["observation"]

            assert observe_turn()["status"] == "running"
            replay = steer(client, send)
            assert ack == replay, (ack, replay)
            steer(client, {**send, "text": "a different steer"}, status=409)
            assert provider.calls == 1
        finally:
            (root / "release-tool").touch()

        def settled():
            found = client.api("prompts/receipt", lookup)["receipt"]
            return found if found["state"] == "settled" else None

        original = until(settled, "original Turn to settle")
        assert original["input_id"] == receipt["input_id"] and original["turn_id"] == receipt["turn_id"]
        delivered = steer(client, inspect)
        assert delivered["delivery"] == "applied", delivered
        turn, = client.api("session")["turns"]
        assert turn["id"] == target["turn_id"] and turn["answer"] == marker, (turn["outcome"], turn["answer"])
        observed = observe_turn()
        assert observed["status"] == "completed" and observed["result"]["answer"] == marker, observed
        assert (root / "tool-started").read_text() == "run"
        assert provider.calls == 2, provider.calls
        users = [m["content"] for m in provider.transcript[-1] if m["role"] == "user"]
        assert users == [PROMPT, STEER], users
    with BrowserOwner(root, aw, provider, env) as restored:
        assert restored.api("prompts/receipt", lookup)["receipt"] == original
        assert steer(restored, inspect) == delivered
        steer(restored, send, status=409)
        assert restored.api("prompts", command, status=202)["run_id"] == original["run_id"]
        current = restored.api("session")
        selected = restored.api("session/open", {"expected_revision": current["revision"],
            "session_id": command["session_id"], "branch": command["branch_id"]})
        view = {"expected_instance": selected["instance"], "expected_revision": selected["revision"],
                "session_id": command["session_id"], "branch_id": command["branch_id"]}
        query = {**view, "search": ""}
        mine = restored.api("prompts/history", {**query, "filter": "mine"})
        pure = restored.api("prompts/history", {**query, "filter": "turns"})
        opening, update = [i for i, m in enumerate(turn["context_messages"]) if m["role"] == "user"]
        human = [opening] if native else [update, opening]
        assert mine == {"matches": [{"turn_index": 0, "message_index": i, "origin": "human"}
                                    for i in human], "more": False}, mine
        assert pure == ({"matches": [], "more": False} if native else mine), pure
        if native:
            instance = selected["instance"]
            history = {"op": "prompt_history", **query, "filter": "mine"}
            assert native_command(root, aw, env, instance, history) == mine
            assert native_command(root, aw, env, instance, {**history, "filter": "turns"}) == pure
            assert native_command(root, aw, env, instance, {**history, "filter": "all", "search": STEER}) == {
                "matches": [{"turn_index": 0, "message_index": update, "origin": "unknown"}], "more": False}
            native_command(root, aw, env, instance, {**history, "expected_instance": snap["instance"]}, status=409)

            queue = {"op": "queue_status", **view}
            for field, value in (("expected_instance", snap["instance"]), ("expected_revision", selected["revision"] + 1),
                                 ("session_id", str(uuid4())), ("branch_id", str(uuid4()))):
                native_command(root, aw, env, instance, {**queue, field: value}, status=409)

            def queue_status(held):
                admission = restored.api("prompts/queue", {**view, "action": "list"})["admission"]
                assert admission["held"] is held
                status = restored.api("prompts/queue", {**view, "action": "status"})
                reason = "Session chat attempt budget exhausted"
                assert status["budget"] == {"reason": reason, "reset_at": None}, status
                assert status["balances"] == [
                    {"kind": "balance", "scope": "session", "limit": {"attempts": 2}, "period": "total",
                     "used": 2, "reserved": 0, "remaining": 0, "renews_at": None},
                    {"kind": "blocked", "reason": reason, "renews_at": None},
                ], status
                report = native_command(root, aw, env, instance, queue)
                assert report == {**status, "admission": admission}, report
                return admission["revision"]

            revision = queue_status(False)
            restored.api("prompts/queue", {**view, "action": "hold", "agent_revision": revision})
            held = queue_status(True)
            assert held > revision

            def change(action, rev, **options):
                return native_command(root, aw, env, instance, {
                    "op": "queue_control", "target": view,
                    "change": {"action": action, "agent_revision": rev},
                }, **options)

            change("resume", revision, status=409)
            assert queue_status(True) == held
            assert change("resume", held) == {}
            opened = queue_status(False)
            assert opened > held
            assert change("hold", opened) == {}
            assert queue_status(True) > opened
        assert provider.calls == 2 and (root / "tool-started").read_text() == "run"
    print("PASS (" + ("native CLI" if native else "browser") + "): one original Input, one applied steer, one Turn, "
          "one real Process, two model requests; original send receipt recovery, exact replay, stale target rejection, "
          "applied steer, MCP observation, cold lookup.")


def run_composer_ide(root, aw, env, vscode, extra, **settings):
    from vscode_host import run_vscode

    return run_vscode(root, env, root, vscode, extra,
                      settings={"awSelection.executable": str(aw), "awSelection.socket": str(root / "owner.sock")},
                      test_host="test_composer_host.cjs",
                      test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(root / "owner.sock"),
                                **settings})


def exercise_ide(root, aw, provider, vscode, extra):
    from vscode_host import run_vscode

    env = owner_env(root)
    marker = workspace(root)
    with BrowserOwner(root, aw, provider, env) as client:
        observed = run_vscode(root, env, root, vscode, extra,
                              settings={"awSelection.executable": str(aw), "awSelection.socket": str(root / "owner.sock")},
                              test_host="test_steer_host.cjs",
                              test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(root / "owner.sock"),
                                        "AW_IDE_PROMPT": PROMPT, "AW_IDE_STEER": STEER, "AW_IDE_MARKER": marker})
        lookup = {"request_id": observed["request_id"]}
        command = {"op": "steer", "action": "inspect", **lookup, "key": observed["key"]}
        receipt = client.api("prompts/receipt", lookup)["receipt"]
        assert receipt["state"] == "settled" and receipt["turn_id"] == observed["turn_id"]
        delivered = native_command(root, aw, env, client.api("session")["instance"], command)
        assert delivered["delivery"] == "applied"
        assert provider.calls == 2
        assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"] == [PROMPT, STEER]
        assert (root / "tool-started").read_text() == "run"
    with BrowserOwner(root, aw, provider, env, session_id=observed["session_id"]) as restored:
        assert restored.api("prompts/receipt", lookup)["receipt"] == receipt
        assert native_command(root, aw, env, restored.api("session")["instance"], command) == delivered
        assert provider.calls == 2 and (root / "tool-started").read_text() == "run"
    print("PASS: real IDE concurrent steer, same original Turn and Process, read-only branch browsing, and cold receipt lookup.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--native", action="store_true", help="Use stock native CLI steering instead of browser actions")
    parser.add_argument("--vscode", type=Path, help="Optional real editor workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    aw = args.aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), CodingProvider) as provider:
        provider.calls, provider.transcript = 0, []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            if args.vscode:
                exercise_ide(Path(tmp), aw, provider, args.vscode.resolve(), args.vscode_arg)
            else:
                exercise(Path(tmp), aw, provider, args.native)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
